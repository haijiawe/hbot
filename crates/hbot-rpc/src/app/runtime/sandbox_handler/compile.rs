//! 编译与 isolate 生命周期：缓存命中、编译失败回退、按指纹替换 worker。
//!
//! 从 `mod.rs` 拆出：这里是「代码变了怎么办」的全部决策；
//! 调度（tick / 消息 / 作业）留在父模块，不碰编译细节。

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use hbot_code::{CompiledProject, Sandbox};
use hbot_core::HbotError;

use crate::app::debug::BreakpointTarget;
use crate::app::runtime::files::declared_files;
use crate::app::runtime::jobs::declared_jobs;
use crate::app::runtime::net::http_config;
use crate::app::runtime::send::declared_egress;
use crate::app::runtime::sql::declared_sql;
use crate::app::runtime::waits::declared_session;

use super::util::{declared_group, declared_schedules, device_apps, lock, sandbox_start_error};
use super::{CRASH_BUDGET_LIMIT, SandboxHandler};

/// 一个 worker 槽位：指纹一致就复用，不一致说明代码变了，换新 isolate。
pub(super) struct Worker {
    fingerprint: String,
    /// isolate 句柄。**故意不加锁**：串行化由本模块的槽位守卫负责（`run()` 在
    /// dispatch 期间一直持有 `workers[i]` 的锁 + 会话稳定哈希绑定，见本模块第 2 条
    /// 硬约束），不是靠这把锁。`Sandbox::dispatch` 本身是 `&self` + `Sync`，多个线程
    /// 同时调它**不会 UB**——worker 会串行执行并按到达顺序回复，但突发超过指令通道
    /// 深度会退化成一串 [`CodeError::SandboxDead`]（`hbot-code` 的 `dispatch` 文档
    /// 原话是"不要依赖这个类型做串行化"）。
    /// **所以别以为这里没有锁就可以并发 dispatch 同一个 isolate**；真要并行请加
    /// worker 槽位（`MAX_ISOLATES`），不要给这个句柄加锁。
    ///
    /// 历史上这里曾经是 `Arc<Mutex<Sandbox>>`，唯一原因是当时 `Sandbox` 持有一个裸
    /// `std::sync::mpsc::Receiver<()>` 而失去 `Sync`；`crates/hbot-code` 把那个字段改成
    /// `Mutex<Option<..>>` 之后 `Sandbox: Send + Sync`（该 crate 内有断言测试），
    /// 这把锁就成了纯粹的额外开销（还多一次跨线程取锁），已撤掉。
    pub(super) sandbox: Arc<Sandbox>,
}

impl SandboxHandler {
    /// 取（必要时编译）当前代码的编译产物。
    ///
    /// 返回的指纹**一定是实际服务的那一版的指纹**：编译失败时它是上一版成功版本的指纹，
    /// 所以 `worker()` 的"指纹变了就换 isolate"逻辑不会被一次失败带偏。
    pub(super) async fn compiled(&self) -> Result<(String, Arc<CompiledProject>), HbotError> {
        let mut fingerprint = self.fingerprint().await?;

        if let Some(hit) = lock(&self.hot).hit(&fingerprint) {
            return Ok(hit);
        }
        if let Some(fallback) = lock(&self.hot).fallback_on_failure(&fingerprint) {
            return Ok(fallback);
        }

        // 去抖：新指纹先等窗口，等连番保存落定后再取一次指纹（可能又变了）。
        let deadline = {
            let mut hot = lock(&self.hot);
            hot.debounce(&fingerprint, Instant::now(), self.debounce)
        };
        if let Some(deadline) = deadline {
            tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await;
            fingerprint = self.fingerprint().await?;
            if let Some(hit) = lock(&self.hot).hit(&fingerprint) {
                return Ok(hit);
            }
            if let Some(fallback) = lock(&self.hot).fallback_on_failure(&fingerprint) {
                return Ok(fallback);
            }
        }

        // 串行编译：并发消息在这里排队，前一个编译完后面的直接命中缓存。
        let _guard = self.compile_lock.lock().await;
        if let Some(hit) = lock(&self.hot).hit(&fingerprint) {
            return Ok(hit);
        }
        if let Some(fallback) = lock(&self.hot).fallback_on_failure(&fingerprint) {
            return Ok(fallback);
        }

        self.compiles.fetch_add(1, Ordering::Relaxed);
        let root = self.project_root.clone();
        // **恒用 Debug 构建**：只有 Debug 构建里才插了 `__hbot_trace` 探针，断点才可能命中。
        // 代价靠"没断点就不 arm"抵消 —— 探针快路径是一句 `if (__hbot_dbg && …)`，
        // 未 arm 时每条语句多一次全局读，实测 10 文件 24µs vs release 27µs（噪声内）；
        // arm 后 probe-dense 最坏 4.64×（`crates/hbot-code/tests/s1_debug_instrument.rs`）。
        // 若这里退回 `compile_project`（release），`debug_set_breakpoints` 会**静默永不命中**。
        let compiled = tokio::task::spawn_blocking(move || hbot_code::compile_project_debug(&root))
            .await
            .map_err(|error| {
                HbotError::internal(format!("编译任务失败（bot {}）：{error}", self.bot_id))
            })?;

        match compiled {
            Ok(project) => {
                let project = Arc::new(project);
                tracing::info!(
                    bot = %self.bot_id,
                    root = %self.project_root.display(),
                    modules = project.modules().len(),
                    fingerprint = %fingerprint,
                    "生成代码已编译（缓存已更新）"
                );
                lock(&self.hot).mark_compiled(&fingerprint, Arc::clone(&project));
                Ok((fingerprint, project))
            }
            Err(error) => {
                // 编译错误是"用户代码有问题"：写进日志表 + RunLog（UI 的诊断面板从这两处读），
                // 然后决定是继续服务上一版还是如实报错。
                self.record_error_line(format!("生成代码编译失败：{error}"))
                    .await;
                tracing::warn!(
                    bot = %self.bot_id,
                    root = %self.project_root.display(),
                    error = %error,
                    fingerprint = %fingerprint,
                    "生成代码编译失败"
                );

                // 先把"上一版"取出来放语句里（守卫随之释放）：`match lock(&self.hot)...`
                // 这种写法会让守卫活到整个 `match` 结尾，分支里再 `lock(&self.hot)` 就是
                // 同一个 std Mutex 的二次加锁——同线程直接死锁（曾经真的挂住过用例）。
                let last_good = lock(&self.hot).last_good();
                match last_good {
                    Some((last_good_fingerprint, project)) => {
                        // §6.2 / §6.4：编译失败**不替换**正在运行的版本，消息继续被处理。
                        lock(&self.hot).mark_failed(&fingerprint);
                        tracing::warn!(
                            bot = %self.bot_id,
                            serving = %last_good_fingerprint,
                            "编译失败：继续使用上一版已编译代码服务"
                        );
                        Ok((last_good_fingerprint, project))
                    }
                    None => Err(HbotError::invalid(format!(
                        "生成代码编译失败，且当前没有可用的已编译版本：{error}。\
                         这条消息保持未处理状态（inbound 未标记 processed），修好代码后会自动重试"
                    ))),
                }
            }
        }
    }

    /// 取（必要时创建/替换）某个 worker 的 isolate，并返回持有该槽位锁的守卫。
    ///
    /// 守卫生存期 = 一次 `dispatch`：同一个 isolate 永远不会被两条消息同时使用
    /// （QuickJS 运行时是单线程的，并发投递只会让超时判定失真）。
    pub(super) async fn worker(
        &self,
        index: usize,
        fingerprint: &str,
        project: &Arc<CompiledProject>,
    ) -> Result<tokio::sync::MutexGuard<'_, Option<Worker>>, HbotError> {
        // 崩溃预算封顶：不再自动重启（§6.4），明确报错而不是静默重试。
        if lock(&self.hot).is_blocked(fingerprint) {
            return Err(HbotError::internal(format!(
                "isolate 连续崩溃 {CRASH_BUDGET_LIMIT} 次（指纹 {fingerprint}），已停止自动重启；\
                 改代码会产生新指纹并自动重置预算，或查看日志定位代码问题"
            )));
        }

        let slot = self.workers.get(index).ok_or_else(|| {
            HbotError::internal(format!("worker 槽位 {index} 越界（bot {}）", self.bot_id))
        })?;
        let mut guard = slot.lock().await;

        let stale = guard
            .as_ref()
            .map(|worker| worker.fingerprint != fingerprint)
            .unwrap_or(true);
        if stale {
            // 旧 isolate 的 Drop 会 `recv_timeout(handler_timeout + 1s)` 等它的 OS 线程
            // 退出（默认最多 3 秒），必须在阻塞线程里丢。
            //
            // 必须把**整个 `Worker`** move 进去，不能只 clone 一个 `Arc` 进去丢：join
            // 发生在最后一个强引用被 drop 的那一刻，而 `guard.take()` 之后最后那个引用
            // 就在 `previous` 里——只丢 clone 的话，真正触发 join 的是 `previous` 在
            // async 线程上的析构，等于没搬，reactor 照样卡满整个预算。
            self.isolate_stopped(index);
            if let Some(previous) = guard.take() {
                tokio::task::spawn_blocking(move || drop(previous))
                    .await
                    .map_err(|error| {
                        HbotError::internal(format!(
                            "回收旧 isolate 失败（bot {}）：{error}",
                            self.bot_id
                        ))
                    })?;
            }

            let limits = self.limits;
            let project = Arc::clone(project);
            let root = self.project_root.clone();
            let cpu = Arc::clone(&self.worker_cpu[index]);
            let spawned = tokio::task::spawn_blocking(move || {
                // `http.get` 的真传输：清单的 `permissions.http`（空表 = 全禁）由
                // `hbot-code` 判，这里只负责把"清单 + 真 transport"装进沙箱。
                // 清单缺失/非法时退回全禁，绝不让沙箱因此起不来（见 `net::http_config`）。
                let http = http_config(&root);
                Sandbox::spawn_with_http_and_cpu((*project).clone(), limits, http, cpu)
            })
            .await
            .map_err(|error| {
                HbotError::internal(format!(
                    "isolate 启动任务失败（bot {}）：{error}",
                    self.bot_id
                ))
            })?;
            let sandbox = match spawned {
                Ok(sandbox) => Arc::new(sandbox),
                Err(error) => {
                    tracing::error!(bot = %self.bot_id, error = %error, "isolate 启动失败");
                    return Err(sandbox_start_error(error));
                }
            };

            // 设备能力：闸 + 后端 + 清单里的应用白名单，都在这里装（每个新 isolate 装一次）。
            // 漏掉这一步只会让 `ctx.device.*` 全部报"尚未装配"，是明确的失败，不是静默放行。
            if let Some(assembly) = &self.device {
                sandbox.set_device(Arc::clone(&assembly.gate), Arc::clone(&assembly.backend));
                sandbox.set_device_apps(device_apps(&self.project_root));
            }

            // 状态能力：工厂现读一次清单，把两个端口装进沙箱（每个新 isolate 装一次）。
            // 漏掉这一步只会让 `ctx.kv.*` 报"尚未装配"，是明确的失败，不是静默放行。
            if let Some(source) = &self.state {
                let (state, history) = source.handles(&self.project_root);
                sandbox.set_state(state, history);
            }

            // 智能能力：工厂现读一次清单，把模型客户端装进沙箱（每个新 isolate 装一次）。
            // 漏掉这一步只会让 `ctx.ai.complete` 报"尚未装配"，是明确的失败，不是静默放行。
            if let Some(source) = &self.ai
                && let Some(client) = source.client(&self.project_root)
            {
                sandbox.set_ai(client);
            }

            // 定时计划：清单里 `capabilities.timer` 现读一遍装进槽位（每个新 isolate 装一次）。
            //
            // 用 `clock.now()` 而不是"进程启动时刻"：热重载换版本时计划重新对齐到当前
            // 时刻，不会因为 isolate 换了就把"下一次触发"倒退回去。
            let schedules = declared_schedules(&self.project_root);
            if !schedules.is_empty() {
                sandbox.set_schedules(&schedules, self.clock.now());
            }

            // 作业能力：清单里 `capabilities.jobs` 现读一遍，连同入队端口装进槽位
            // （每个新 isolate 装一次）。声明表与端口一起装：只装端口会让"声明了才准入队"
            // 变成"装配了就能入队"。
            if let Some(queue) = &self.jobs {
                sandbox.set_jobs(
                    &declared_jobs(&self.project_root),
                    Arc::clone(queue) as Arc<dyn hbot_code::jobs::JobQueue>,
                );
            }
            // 会话等待：声明开关与端口一起装（每个新 isolate 装一次）。只装端口会让
            // "声明了才准开等待"变成"装配了就能开"。
            if let Some(queue) = &self.waits {
                sandbox.set_session(
                    declared_session(&self.project_root),
                    Arc::clone(queue) as Arc<dyn hbot_code::session::WaitQueue>,
                );
            }
            // 出站能力：清单里 `capabilities.send` / `capabilities.notify` 现读一遍，连同端口一起装
            // （每个新 isolate 装一次）。三样一起装的理由同 `set_session`：只装端口会让「声明了才准发」
            // 变成「装配了就能发」，只装声明会让 `send` 永远拿不到队列。
            if let Some(queue) = &self.send {
                let (declared, target) = declared_egress(&self.project_root);
                sandbox.set_egress(declared, target, Arc::clone(queue));
            }
            // SQL 能力：声明开关与后端一起装（每个新 isolate 装一次）。声明层现读清单，
            // 后端是那个共享的 schema 集 —— 真正的隔离在 store 侧（每 bot 一个文件）。
            if let Some(backend) = &self.sql {
                sandbox.set_sql(
                    declared_sql(&self.project_root),
                    Arc::clone(backend) as Arc<dyn hbot_code::sql::SqlBackend>,
                );
            }
            // 文件能力：声明（读 / 写两半）与后端一起装。声明层现读清单，后端把路径钉在项目根上。
            // 只装端口会让「声明了才准写」变成「装配了就能写」，与前面几个能力同一条纪律。
            if let Some(backend) = &self.files {
                sandbox.set_files(
                    declared_files(&self.project_root),
                    Arc::clone(backend) as Arc<dyn hbot_core::FileStore>,
                );
            }
            // 群管能力：动作白名单与平台动作端口一起装。没装配端口时 `ctx.group.perform`
            // 会报 `HBOT_GROUP_UNAVAILABLE`；白名单为空时先撞 `HBOT_GROUP_NOT_DECLARED`。
            sandbox.set_group(
                declared_group(&self.project_root),
                self.group.clone(),
                self.group_requests.clone(),
                self.group_approval.clone(),
            );
            tracing::debug!(
                bot = %self.bot_id,
                worker = index,
                fingerprint = %fingerprint,
                "isolate 已就绪"
            );
            // 新 isolate 出生时把当前断点补上去（"先设断点、后启动 bot"这条路径）：
            // `debug_set_breakpoints` 只能推给**已经存在**的沙箱，而 sandbox 是第一条消息
            // 到来时才建的，漏了这一步用户会看到"断点设了但没停住"。
            //
            // 必须先于把 `sandbox` move 进 `Worker`，所以要 clone 一个句柄给登记表。
            self.debug.attach(
                self.bot_id,
                Arc::clone(&sandbox) as Arc<dyn BreakpointTarget>,
            );
            *guard = Some(Worker {
                fingerprint: fingerprint.to_owned(),
                sandbox,
            });
            self.isolate_started(index);
        }

        Ok(guard)
    }
}
