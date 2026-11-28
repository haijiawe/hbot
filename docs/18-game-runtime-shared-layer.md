# 18 — 游戏运行时共享层：设计

> 状态：**Draft**（设计稿；本文不含实现代码）｜2026-11-28
> 目标：给“会玩游戏的模型”提供跨游戏共享的**观察、操作、时序**层；模型只负责策略，HBot 负责手和眼。
> 执行计划：[`plans/2026-11-28-game-runtime-execution.md`](plans/2026-11-28-game-runtime-execution.md)
> 代码基线：`f8a81f9`。本文行号以该提交为准，落地后会漂移。

---

## 0. 先记住的七条

1. **动作类不走 Agent 工具。** `operate_screen` 一次一个动作、每次审批，适合低频操作；实时动作游戏必须走本地 IPC / `DeviceBackend`。
2. **共享层只收跨游戏不变的部分。** 截帧、输入、时序、帧流、急停、遥测是共享层；键位、UI 坐标、连招帧数据、关卡知识、策略模型是游戏适配层。
3. **行为树不做主循环。** 行为树是决策结构，不是执行器；最多放适配层做技能选择或反射兜底，不能挡在输入前面。
4. **先单机 / 自建服。** 只做用户本机、单机或自建服务器；不做在线排位/公共服自动对战，不做反作弊绕过，不做内存读取/注入。在线 co-op/私服另议。
5. **P0 用最难的实时控制压共享层。** 综合最难选《只狼》；如果只下一个，下它。帧级输入再补《蔚蓝》；连招再补《鬼泣 5》。
6. **不放松现有设备闸。** 游戏会话是**一个新的、显式的、有 TTL 的租约**，不是把全局 2 帧/秒改成 60 帧/秒。
7. **本文是设计，不是完成声明。** 现有代码只有设备原语和 Agent 工具，没有帧流、相对鼠标、动作调度器、本地 IPC、GameProfile。

---

## 1. 范围

### 1.1 做

- 一个模型无关的 `GameIo` / `GameSession` 共享层。
- 30–60 fps 的帧流，带 `seq + 时间戳`，旧帧可丢。
- 60–120 Hz 的时间戳动作队列：按住/松开、相对鼠标、组合键、批处理、急停。
- `127.0.0.1` 本地 IPC，模型进程直连；帧走二进制，动作走 JSON/二进制。
- `GameProfile`：进程、窗口、分辨率、键位、灵敏度、截帧区域、tick、日志路径。
- adapter 边界：原生窗口（Windows 先做）、网页 CDP、Minecraft 协议。
- 指标、录制回放、失焦暂停、急停、审计。

### 1.2 不做

- 不做游戏策略模型，不做行为树主循环。
- 不做内存读取、代码注入、反作弊绕过、内核驱动。
- 不做在线排位/公共服的自动对战；在线 co-op、私服、官方 bot API 另议，前提是游戏/房主明确允许且不绕反作弊。
- 不承诺一次覆盖所有游戏；P0 只做 Windows 单机窗口化游戏。
- 不把游戏专属逻辑塞进核心；核心不允许出现 `if game == "..."`。

---

## 2. 分层：什么是共享层，什么不是

| 层 | 内容 | 归属 | 判据 |
|---|---|---|---|
| L0 设备 I/O | 截帧、键鼠注入、焦点、DPI、窗口枚举 | **共享层核心** | 跨游戏不变 |
| L1 观察 | `Frame`、`seq/ts`、格式、区域裁剪、状态 schema | **共享层核心** | 只描述“看到什么” |
| L2 时序/控制 | 动作队列、60–120Hz 调度、按住状态、批处理、急停 | **共享层核心** | 只描述“什么时候做什么” |
| L3 运动原语 | 转向、视角、瞄准、连招、跳跃、闪避 | **半共享插件库** | 可跨品类复用，但参数化 |
| L4 适配层 | `GameProfile`、键位、UI 坐标、连招帧数据、状态提取 | **每游戏/每品类** | 不能进核心 |
| L5 策略 | 你的游戏模型 | **模型侧** | HBot 不实现 |
| L6 遥测 | 延迟打点、录制、回放、指标 | **共享层核心** | 跨游戏不变 |

一句话：**共享层是“手、眼、节拍器和记录仪”，不是“游戏大脑”。**

---

## 3. 现状基线

### 3.1 已有的

- `DeviceBackend` 契约：`screenshot`、`capture_window`、`ocr`、`input`、`windows`、`clipboard`，见 `crates/hbot-core/src/device.rs:767`。
- `InputAction` 已有 9 个变体：`Click`、`Text`、`Combo`、`Move`、`MouseDown`、`MouseUp`、`Scroll`、`KeyDown`、`KeyUp`，见 `crates/hbot-core/src/device.rs:385`。
- Windows 后端已有绝对移动、按下/抬起、滚轮、单键按住/释放，见 `crates/hbot-device/src/windows/input.rs`；截屏/窗口截图/输入入口在 `crates/hbot-device/src/windows/capture.rs` 与 `windows/mod.rs`。
- Agent 侧 `operate_screen` 暴露 9 个 action，见 `crates/hbot-agent/src/tools/input.rs:114`。
- bot 代码侧 `ctx.device` 暴露 14 个方法，键表在 `crates/hbot-code/src/runtime/device_api.rs:70`。
- Agent 输入的目标进程/白名单/审计在 `crates/hbot-rpc/src/app/device/gate.rs` 的 `authorize` 与 `agent_auth.rs` 的 `authorize_tool` / `authorize_tool_impl`；会话后端在 `crates/hbot-rpc/src/app/device/agent_backend.rs` 的 `SessionScopedBackend`。

### 3.2 缺的（本设计要补）

- 没有**相对鼠标**和**光标位置**；`Move` 只有绝对坐标。
- 没有**带时间戳的动作队列**；一次工具调用只执行一个动作，实时连招会卡在审批和回合上。
- 没有**帧流/环形缓冲**；现有截屏是“调用一次抓一张”，不是持续流。
- 没有**本地 IPC**；模型进程只能通过 Agent 工具或 bot JS 间接操作。
- 没有 `GameProfile`、没有 60–120Hz 调度器、没有失焦暂停/急停、没有延迟 p50/p95。
- 现有 `DeviceRateLimits` 默认 20 次/秒、2 帧/秒，见 `crates/hbot-core/src/device.rs:557`。这个默认是安全基线，不是游戏帧率。

---

## 4. 架构与数据流

```text
┌──────────────┐   帧流(二进制)   ┌──────────────┐
│ 游戏窗口      │ ───────────────> │ FrameStream   │
│ (Sekiro 等)   │                  │ ring buffer   │
└──────┬───────┘                  └──────┬───────┘
       │ 系统输入                         │ 最新帧
       │                                v
┌──────┴───────┐   ActionBatch   ┌──────────────┐
│ DeviceBackend│ <────────────── │ ActionScheduler│
│ SendInput    │                 │ 60–120Hz      │
└──────────────┘                 └──────┬───────┘
                                         │ 本地 IPC
                                         v
                                  ┌──────────────┐
                                  │ 模型进程      │
                                  │ policy 5–20Hz │
                                  └──────────────┘
```

三条硬规则：

1. **模型不在控制回路里等审批。** 会话开始前一次性授权租约；动作下发只经过调度器和 `DeviceBackend`。
2. **帧流只保留最新。** 消费者慢就丢旧帧；不排队、不补帧，避免“看到的是 200ms 前”。
3. **动作带时间戳。** 调度器按目标时间执行，模型输出“未来 50–200ms 的动作块”，不是“现在按一下”。

---

## 5. 核心接口（示意，不是最终签名）

### 5.1 `GameIo`

```rust
pub trait GameIo: Send + Sync {
    fn capabilities(&self) -> GameIoCapabilities;
    fn frame(&self) -> Result<Frame, GameIoError>;
    fn cursor(&self) -> Result<Point, GameIoError>;
    fn act(&self, batch: &ActionBatch) -> Result<(), GameIoError>;
}
```

- `frame()` 返回**最新一帧**，不是阻塞等待下一帧；需要持续流就订阅 `FrameStream`。
- `cursor()` 是相对鼠标的基准；没有它，模型无法做“相对位移”。
- `act()` 接收一批带时间戳的动作；空批次合法，用于心跳。

### 5.2 `Frame`

```rust
pub struct Frame {
    pub seq: u64,
    pub captured_at: Instant,
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat, // BGRA8 / RGBA8 / JPEG
    pub bytes: Arc<[u8]>,
    pub source: FrameSource, // Monitor(u32) / Window(u64)
}
```

- `seq` 单调递增；`captured_at` 用同一时钟（QPC）打点。
- 默认只给游戏窗口，不给整屏；能裁区域就裁，能缩放就缩放。
- 格式优先 BGRA/RGBA 给本地模型；跨进程/远程再编码 JPEG/PNG。

### 5.3 `ActionBatch` / `TimedAction`

```rust
pub struct ActionBatch {
    pub actions: Vec<TimedAction>,
}

pub struct TimedAction {
    pub at_ms: u32,       // 相对批次开始；0 = 立即
    pub action: GameAction,
}

pub enum GameAction {
    MouseMoveRelative { dx: i32, dy: i32 },
    MouseMoveAbsolute { x: i32, y: i32 },
    MouseButton { button: MouseButton, down: bool },
    Scroll { notches: i32 },
    Key { key: String, down: bool },
    Text { text: String },
    Wait { ms: u32 },
}
```

要求：

- `dx/dy` 是相对位移，不是绝对坐标；FPS/3D 视角必须用它。
- `Key down` 和 `Key up` 成对出现；调度器负责“会话结束时释放所有按住的键”。
- 批次上限建议 50–100 个动作；超过就拆批，不塞一个巨大的 JSON。

### 5.4 `GameProfile`

```json
{
  "id": "sekiro",
  "adapter": "native-window",
  "process": "sekiro.exe",
  "capture": { "mode": "window", "fps": 30, "region": null, "scale": 1.0 },
  "input": { "mouse": "relative", "sensitivity": 1.0, "tick_hz": 60 },
  "keys": { "forward": "w", "attack": "mouse_left", "guard": "mouse_right" },
  "limits": { "max_batch": 50, "lease_seconds": 300 },
  "stop": { "hotkey": "f12", "on_focus_loss": true }
}
```

- `process` 只填进程名，不填路径；与现有设备白名单同一口径。示例里的 `sekiro.exe` 是待确认值，安装后以实际进程名为准。
- `keys` 是语义映射，不是硬编码；不同游戏只换 profile。
- `GameProfile` 必须可校验：缺进程、非法 fps、非法 tick、空 stop 规则都拒绝加载。

### 5.5 `GameSession` 本地 IPC

- 监听 `127.0.0.1`，默认端口随机；只接受带 token 的本地连接。
- 消息：`hello` / `hello_ack`（能力、profile、版本）、`frame`（二进制 + 元数据）、`actions`（`ActionBatch`）、`ack`、`stop`。
- 背压：帧通道只保留最新；动作通道有界队列，满了拒绝并让模型重发，不无限堆积。
- 断连：立即停止输入、释放按住键、结束租约；不保留“僵尸会话”。

---

## 6. 关键设计决定

| # | 决定 | 为什么 | 不选什么 |
|---|---|---|---|
| D1 | 模型进程本地直连，不走 Agent 工具 | LLM 回合 + 审批是秒级；动作游戏要 20–60Hz | 不用 `operate_screen` 做主循环 |
| D2 | 动作带时间戳、批量下发 | 模型推理抖动时，调度器仍能按节奏执行 | 不做“一次调用一个动作” |
| D3 | 相对鼠标 + 光标位置 | 3D 视角需要位移，不是每次绝对跳点 | 不把绝对坐标当唯一输入 |
| D4 | 60–120Hz 调度器，不做行为树 | 行为树增加决策层延迟；模型直接出动作 | 行为树只做反射/安全兜底 |
| D5 | 帧流丢旧帧 | 感知要最新画面，排队只会增加延迟 | 不做“每帧都处理”的 FIFO |
| D6 | 新游戏租约，不放松全局限速 | 现有 20 次/秒、2 帧/秒是安全基线 | 不把默认改成 60 帧/秒 |
| D7 | 共享层只收跨游戏不变的部分 | 避免核心被游戏专属逻辑污染 | 不把键位/UI/连招塞进核心 |
| D8 | P0 只做 Windows 原生窗口 | 先把最难的实时控制打通 | 不一开始铺网页/MC/三平台 |

---

## 7. 最难的测试矩阵

### 7.1 P0：只狼（Sekiro: Shadows Die Twice）

**为什么是它：** 3D 视角 + 弹反窗口 + 姿态/血量 + 敌人连续动作，同时压截帧延迟、输入时序、焦点稳定和动作反馈。单机、无联机依赖，失败信号清楚（死/弹反成功）。

**P0 要证明：**

- 30 fps 截帧下，模型能看到敌人起手；
- 相对鼠标能转视角，不跳；
- 按住防御/攻击/垫步能按时间执行；
- 失焦/切窗口立即暂停输入；
- 10 分钟不卡死、不粘键。

### 7.2 P1：蔚蓝（Celeste）

压**帧级输入**：冲刺、跳跃、抓墙的窗口很窄；2D、低硬件、确定性高。它不压 3D 视角，但最能暴露调度器抖动和输入缓冲问题。如果只狼跑不动，先下它也能验共享层。

### 7.3 P2：鬼泣 5（Devil May Cry 5）

压**连招/取消/长动作序列**：动作块、输入缓冲、按住/松开、提前取消。它不要求 1 帧精度，但要求动作序列不能乱。

### 7.4 P3：街头霸王 6 训练模式（可选）

压**1 帧连接**和同时按键；只在离线训练模式，不碰在线对战。它是输入时序的极限测试，不适合作为第一个 P0（观感和策略变量太多）。

### 7.5 适配层回归（不是 P0）

- **Minecraft Java 自建服**：协议 bot（azalea/Mineflayer）压长时序、状态、重连；不是屏幕键鼠。
- **网页 Canvas 动作游戏**：CDP/Playwright 直接发事件压低延迟；DOM 游戏不需要像素识别，Canvas 游戏仍走截帧。

> 只下一个：**只狼**。它是共享层最狠的综合压力测试；帧级输入再补蔚蓝，连招再补鬼泣 5。

---

## 8. 安全与授权

- **只做单机/自建服**；在线排位/公共服的自动对战不做；在线 co-op、私服、官方 bot API 另议（需明确允许，不绕反作弊）。
- **不读取内存、不注入、不绕反作弊、不上内核驱动。**
- 目标进程必须在 `allowed_apps` 白名单；一次会话只允许一个目标进程。
- 游戏租约必须由用户显式开始，带 TTL、可见状态、随时停止；默认关闭。
- 本地 IPC 只绑 `127.0.0.1`，带随机 token；不接受局域网/公网连接。
- 失焦、锁屏、用户急停、进程退出 → 立即释放所有按键/鼠标并结束租约。
- 日志只记动作类型/时间/目标进程，不记画面像素、不记 OCR 文本、不记账号。

### 8.1 在线竞技与“陪伴”的边界

- **不是技术做不到，是不把它作为共享层默认场景。** 在线排位/公共服里自动输入，本质是代打/自动化外挂；多数游戏 ToS 禁止，稳定运行往往还要绕反作弊。这条不做。
- **在线 co-op 和排位是两件事。** 私服、好友房、官方 bot API 在明确允许、没有反作弊绕过的前提下，可以后续做 social adapter：bot 当队友/陪练，不冒充真人。
- **“陪伴”不必靠替用户打排位。** 观战解说、语音陪聊、赛后复盘、教练提醒、训练模式/录像分析，都不改变对局公平性，更适合先做。
- **替用户打赢 ≠ 陪伴。** 排位代打会破坏其他真人体验，也会把账号和产品风险拉到不可控；这不是共享层要换来的“陪伴”。

---

## 9. 性能与观测

| 指标 | P0 门槛 | 拉伸目标 |
|---|---|---|
| 截帧间隔 p95 | ≤ 33 ms（30 fps） | ≤ 16.7 ms（60 fps） |
| 动作时间抖动 p95 | ≤ 2 ms | ≤ 1 ms |
| 端到端（帧→动作） p95 | ≤ 100 ms | ≤ 50 ms |
| 失焦暂停 | ≤ 50 ms | ≤ 20 ms |
| 急停到全部释放 | ≤ 100 ms | ≤ 50 ms |
| 连续运行 | 10 分钟无崩溃 | 30 分钟无泄漏 |
| 粘键 | 0 | 0 |
| 回放一致性 | 同输入序列动作日志一致 | 同帧时间戳也一致 |

观测：

- 每段打点：`captured_at`、`frame_sent_at`、`infer_start/end`、`action_queued_at`、`action_executed_at`。
- 记录 p50/p95/p99，不只看平均。
- 录制 `frame seq + action batch`，支持离线回放和回归。
- 失败要能区分：截帧失败、模型超时、动作迟到、焦点丢失、权限拒绝。

---

## 10. 风险与未决

| 风险 | 触发 | 处理 |
|---|---|---|
| `SendInput` 在 Raw Input/DirectInput 游戏里不生效 | 只狼/其他游戏实测无响应 | 先做真机验证；不做内核驱动；必要时改用游戏支持的官方接口或放弃该游戏 |
| WGC/DXGI 抓不到独占全屏/受保护内容 | 黑帧/空帧 | 先窗口化/无边框；保留 `PrintWindow` 回退并明确报错 |
| 60 fps 截帧吃 CPU | 帧间隔抖动、掉帧 | 只截窗口、裁剪、缩放、BGRA 直通；先 30 fps |
| 模型推理慢 | 动作迟到 | 动作块 + 重规划 + 调度器继续执行当前块；不阻塞 |
| 本地 IPC 被本机其他进程连上 | 未授权输入 | 随机 token + 短 TTL + 只绑 loopback + 连接审计 |
| 游戏 ToS/反作弊 | 在线模式 | 只单机/自建服；不做绕过；文档写明 |
| 游戏专属逻辑污染核心 | 出现 `if game` | profile/adapter 边界；核心 code review 拒收 |

未决：

- 共享层 crate 放 `hbot-device` 还是新建 `hbot-game`（建议新建，避免设备契约被游戏语义污染）。
- 模型输入契约：截图 / 状态 / 动作块长度；决定 IPC 帧格式和推理节奏。
- P0 只狼之外，是否同时做蔚蓝做对照。
- 60 fps 是否是 P0 必须，还是 30 fps 先过。
- 网页/MC adapter 的优先级。

---

## 11. 落地顺序

设计冻结后按 [`plans/2026-11-28-game-runtime-execution.md`](plans/2026-11-28-game-runtime-execution.md) 的 M0–M8 推进。顺序不能反：

1. 先量基线（M0）；
2. 帧流（M1）；
3. 输入原语（M2）；
4. 调度器（M3）；
5. 本地 IPC（M4）；
6. Profile + 原生窗口（M5）；
7. 只狼 P0（M6）；
8. 硬化（M7）；
9. 跨游戏回归（M8）。

**在 M1–M4 通过前，不做任何游戏专属策略/连招/关卡逻辑。**
