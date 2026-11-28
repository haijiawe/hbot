//! 磁盘配额账本：写入前预留、写完后结算、失败时回滚；判据在单条 SQL 里。

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use hbot_core::{BotId, Clock, FileError, check_file_quota};
use hbot_store::Store;

use super::ProjectFiles;

/// 磁盘配额的三个输入：给谁记账、账本在哪、上限多少。
///
/// ## 为什么账本在库里而不是扫树
///
/// 配额判据在**每一次写**之前都要问一次「还放得下吗」。扫树是 O(项目) 的磁盘操作，
/// 而热路径上只允许 O(1)（`docs/pitfalls.md` 坑 23）。代价是账本可能与真实磁盘有偏差
/// （用户在 IDE 里手工改文件不经过这里），这是刻意的取舍：配额挡的是「生成代码把盘写满」，
/// 不是安全边界（路径已经钉在项目根里了）。
pub(super) struct FileQuota {
    pub(super) bot_id: BotId,
    pub(super) store: Arc<Store>,
    pub(super) clock: Arc<dyn Clock>,
    /// 上限（字节）；0 = 不限（与 `limits.quotaMb = 0` 同口径）。
    pub(super) limit: u64,
}

impl FileQuota {
    /// 预留 `incoming` 字节；放不下时按 `HBOT_FILE_QUOTA` 报错。
    ///
    /// 判据在**一条 SQL** 里（`repositories/files_usage.rs` 的 `reserve`）：同一 bot 的不同
    /// 会话是并行的，「先读占用、再判够不够、最后加」三步会让两个写都看到同一个旧值。
    fn reserve(&self, path: &str, incoming: u64) -> Result<(), FileError> {
        if incoming == 0 {
            return Ok(());
        }
        let now = self.clock.now().unix_millis();
        let reserved = self
            .store
            .reserve_file_usage(&self.bot_id, incoming, self.limit, now)
            .map_err(|error| FileError::Failed {
                message: format!("配额账本写入失败：{error}"),
            })?;
        if reserved.is_some() {
            return Ok(());
        }
        // 账本说放不下：用 core 的判据造错误（错误形状只有一份，别在 rpc 再写一遍）。
        let used = self.store.file_usage(&self.bot_id).unwrap_or(u64::MAX);
        let verdict = check_file_quota(path, used, incoming, self.limit);
        debug_assert!(
            verdict.is_err(),
            "账本说放不下（used={used} incoming={incoming} limit={}），core 判据却说放得下：两处判据已经不一致",
            self.limit
        );
        verdict?;
        Ok(())
    }

    /// 退掉 `amount` 字节（删除文件、覆盖写变短、写失败回滚）。
    fn release(&self, amount: u64) -> Result<(), FileError> {
        if amount == 0 {
            return Ok(());
        }
        let now = self.clock.now().unix_millis();
        self.store
            .release_file_usage(&self.bot_id, amount, now)
            .map(|_remaining| ())
            .map_err(|error| FileError::Failed {
                message: format!("配额账本回退失败：{error}"),
            })
    }
}

/// 一次写的配额调整结果，用来在写失败时原样撤销。
///
/// 预留与退账都可能发生（覆盖写变短就是退账），所以撤销不是单向的：预留过的要退回去，
/// 退过的要补回来。两者互斥。
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct QuotaAdjust {
    pub(super) reserved: u64,
    pub(super) released: u64,
}

impl ProjectFiles {
    /// 按「写前 / 写后」的实际大小记账：涨了预留差值，跌了退回差值。
    ///
    /// 与 [`Self::reserve_quota`] 的分工：这里的 `after` 是**已知**的最终大小（整文件
    /// 覆盖写），所以不必写完再对账；`write_range` 的最终大小写前算不出来，走另一条路。
    pub(super) fn adjust_quota(
        &self,
        path: &str,
        before: u64,
        after: u64,
    ) -> Result<QuotaAdjust, FileError> {
        let Some(quota) = &self.quota else {
            return Ok(QuotaAdjust::default());
        };
        if after > before {
            let incoming = after - before;
            quota.reserve(path, incoming)?;
            return Ok(QuotaAdjust {
                reserved: incoming,
                released: 0,
            });
        }
        if before > after {
            let shrinking = before - after;
            quota.release(shrinking)?;
            return Ok(QuotaAdjust {
                reserved: 0,
                released: shrinking,
            });
        }
        Ok(QuotaAdjust::default())
    }

    /// 撤销一次 [`Self::adjust_quota`]：写失败了，磁盘上的内容还是原来那份。
    pub(super) fn undo_quota(&self, adjust: &QuotaAdjust, cause: &FileError) {
        let Some(quota) = &self.quota else {
            return;
        };
        let undo = if adjust.reserved > 0 {
            quota.release(adjust.reserved)
        } else if adjust.released > 0 {
            // 回滚预留时路径只进错误文案，给个能看懂的占位而不是原路径（原路径这时
            // 可能已经被写成半截，写进错误里只会误导）。
            quota.reserve("<回滚>", adjust.released)
        } else {
            return;
        };
        if let Err(error) = undo {
            tracing::warn!(
                reserved = adjust.reserved,
                released = adjust.released,
                %error,
                original = %cause,
                "文件写失败之后配额回滚也失败：这个 bot 的账本会偏离实际，重启后可用 set_file_usage 对账"
            );
        }
    }

    /// 写完把账本对齐到实际大小。
    ///
    /// `reserved` 是写前预留的量（上界），`before` / `actual` 是写前写后的真实大小。
    /// 需要补的净变化是 `actual - before`，已经记了 `reserved`，所以只处理差额：
    /// 差额为负就退回去（预留多了、或文件变短了），为正说明上界算错 —— 记 error 留证据，
    /// **不**为了对齐去动一个已经写完的文件。
    pub(super) fn settle_quota(&self, path: &str, before: u64, reserved: u64, actual: u64) {
        let Some(quota) = &self.quota else {
            return;
        };
        let target = i128::from(actual) - i128::from(before);
        let applied = i128::from(reserved);
        let diff = target - applied;
        if diff < 0 {
            let refund = u64::try_from(-diff).unwrap_or(u64::MAX);
            if let Err(error) = quota.release(refund) {
                tracing::warn!(%error, path, refund, "配额对账退账失败：账本会偏高");
            }
        } else if diff > 0 {
            tracing::error!(
                path,
                before,
                reserved,
                actual,
                "按上界预留的配额被实际增长超过：上界算错了，账本会偏低"
            );
        }
    }

    /// 现有文件的字节数；不存在按 0（新建文件不占旧空间）。
    pub(super) fn existing_bytes(&self, path: &Path) -> Result<u64, FileError> {
        match fs::metadata(path) {
            Ok(metadata) => {
                if metadata.is_dir() {
                    return Err(FileError::Invalid {
                        message: format!(
                            "{} 是目录，不是文件：写文件请给一个文件路径",
                            self.display(path)
                        ),
                    });
                }
                Ok(metadata.len())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(0),
            Err(error) => Err(self.failed(path, error)),
        }
    }

    /// 删完之后退账：文件按自身大小，目录按整棵树的文件大小之和。
    ///
    /// 账本回退失败只记 warn、不报错：文件**真的已经删掉了**，这时返回错误会让调用方
    /// 以为删除失败、进而去重试一个不存在的路径。账本偏高是保守方向（少放行，不会多占盘），
    /// 需要精确值时可走 `set_file_usage` 对账。
    pub(super) fn release_after_remove(&self, path: &str, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let Some(quota) = &self.quota else {
            return;
        };
        if let Err(error) = quota.release(bytes) {
            tracing::warn!(bytes, path, %error, "文件已删除，但配额账本回退失败：账本会偏高");
        }
    }
}
