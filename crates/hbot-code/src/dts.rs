//! Generates a project's `hbot.d.ts` — the type surface Monaco and the agent see.
//!
//! Three places describe the same contract and must agree
//! (`docs/02-architecture.md` §6.3，新增宿主 API 的顺序是硬规则):
//!
//! 1. [`crate::runtime::host_api::HOST_MODULE_SOURCE`] — what the virtual `hbot`
//!    module actually exports at runtime;
//! 2. `build_event` in `src/runtime/isolate/event.rs` — which host functions the
//!    `ctx` object carries;
//! 3. [`HOST_DTS`] here — what the editor promises.
//!
//! The tests at the bottom of this file read all three **from source** and fail
//! when one side grows a name the others do not have, so an API cannot be
//! half-shipped: a `d.ts` entry without a runtime export is a red squiggle in
//! Monaco followed by "not a function" at runtime, and a runtime export without
//! a `d.ts` entry makes the agent's correct code look wrong.
//!
//! `hbot.d.ts` is *generated*: it lives in the user's project so the editor can
//! see it, and `AGENTS.md` in the scaffold tells everyone not to hand-edit it.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::error::CodeError;

/// File name written into the project root.
pub const HOST_DTS_FILE: &str = "hbot.d.ts";

/// The generated `hbot.d.ts` text.
///
/// Kept as one `const` so the drift tests can compare it against the runtime
/// without a second copy of the truth: there is exactly one expected text — this
/// one — and it is checked, not duplicated.
pub const HOST_DTS: &str = r#"// hbot.d.ts —— 由 hbot 生成，请勿手改。
//
// 生成源：crates/hbot-code/src/dts.rs（类型）
//         crates/hbot-code/src/runtime/host_api.rs 的 HOST_MODULE_SOURCE（运行时实现）
//         crates/hbot-code/src/runtime/isolate/event.rs 的 build_event（ctx 形状）
// 三者不一致时 crates/hbot-code 的单元测试会红；`hbot check` 也会报不一致。
//
// 项目里只有 'hbot' 一个裸模块名是合法的；其余依赖只能是相对 import（'./x'、'../lib/y'）。
// 运行时没有 fs / net / process / require / eval / 动态 import()。

declare module 'hbot' {
  /** 宿主路由出来的功能包命令。 */
  export interface CommandCtx {
    /** 声明这条命令的功能包 id。 */
    readonly featureId: string;
    /** 清单里声明的命令名（不是用户输入的首词）。 */
    readonly name: string;
    /** 首词之后的参数，已修剪两端空白。 */
    readonly args: string;
    /** 用户原始文本，已修剪两端空白。 */
    readonly raw: string;
  }

  /** 项目内功能包的最小形状；宿主不加载它，`src/main.ts` 显式 import 并调用。 */
  export interface FeatureModule {
    /** 必须与 `feature.json` 的 `id`、目录名一致。 */
    readonly id: string;
    /** 收到消息时执行；是否该执行由调用方按 `ctx.feature` 与 `ctx.command` 判断。 */
    onMessage(ctx: MessageCtx): void | Promise<void>;
  }

  /** 一条入站附件的平台元数据；宿主不下载字节，只转发平台明确给出的字段。
   *  `url` 不保证长期有效，缺失时只能用平台 `fileId` 走对应平台 API。 */
  export interface InboundAttachment {
    /** 平台分类：`image` / `audio` / `file`。 */
    kind: 'image' | 'audio' | 'file';
    /** 平台文件 ID；平台没给时为 `undefined`。 */
    fileId?: string;
    /** 平台给的文件名。 */
    fileName?: string;
    /** 平台给的可公开下载 URL（如 OneBot 图片），可能过期。 */
    url?: string;
    /** 平台给的文件大小（字节）。 */
    fileSize?: number;
    /** 图片宽度（平台给定时）。 */
    width?: number;
    /** 图片高度（平台给定时）。 */
    height?: number;
  }

  /** 一个内嵌键盘按钮（QQ 官方适配器渲染；其它平台退化为纯文本）。 */
  export interface KeyboardButton {
    /** 按钮文字，最多 10 个字符（一个中文汉字算 2 个字符）。 */
    label: string;
    /** 点击后填入/发送的指令，例如 `/今日签`。 */
    command: string;
    /** 点击后是否立即发送；默认只填入输入框（QQ 单聊支持，桌面端可能只插入）。 */
    enter?: boolean;
    /** 指令是否带引用回复本条消息。 */
    reply?: boolean;
  }

  /** `onMessage` 收到的上下文：入站消息/群事件字段平铺 + 本次事件可用的宿主函数。
   *  群事件只在 `defineBot({ groupEvents: true })` 时进入 `onMessage`，
   *  用 `eventType != 'message'` 区分，见 `MessageCtx.eventType`。 */
  export interface MessageCtx {
    /** 机器人 id。 */
    botId: string;
    /** 会话 id；同一会话串行执行。 */
    conversationId: string;
    /** 消息 id，幂等键。注意语义是 **at-least-once**：进程崩溃后启动补偿可能把同一条再执行一次，
     *  所以有副作用的操作要用它自己判重，不要假设只执行一次。
     *  **这不是平台消息 id**（平台消息 id 见 `externalId`）：它是本仓库 `inbound` 表的行主键，
     *  同一事件重放时取值不变，但拿去问平台"这条是哪条"是不对的。 */
    messageId: string;
    /** 平台侧消息 id。
     *  **平台没给 `message_id` 时，这里是本地生成的兜底幂等键**（形如
     *  `"{user_id}-{time}-{fnv1a64:016x}"`，见 `hbot_adapters::platforms::onebot::
     *  fallback_external_id`），**不是平台消息 id**：别拿它去做平台侧的引用回复
     *  （OneBot 的 `reply.data.id` 必须是真 `message_id`，否则整条消息发不出去）。
     *  要判断是不是兜底键，用 `hbot_adapters::platforms::onebot::is_synthetic_external_id`
     *  （框架内部已经用它决定发不发引用段，业务代码一般不需要再判一次）。 */
    externalId: string;
    /** 发送者平台 id。 */
    senderId: string;
    /** 事件类型。普通聊天消息是 `'message'`；OneBot 群事件还可能是
     *  `'member_joined'` / `'member_left'` / `'join_request'` / `'poked'` /
     *  `'message_recalled'`。功能包应按它分支，不要靠文本是否为空猜事件。 */
    eventType: string;
    /** 事件主体平台 id。普通消息等于 `senderId`；入群/退群是当事人，戳一戳是发起者。 */
    actorId: string;
    /** 事件目标平台 id（被戳的人、被撤回的消息等）；没有时是 `null`。 */
    targetId: string | null;
    /** 事件操作者平台 id（如批准入群的管理员）；没有时是 `null`。 */
    operatorId: string | null;
    /** 入群申请句柄（OneBot 的 `flag`）；审批时原样传给 `ctx.group.perform`。 */
    requestId: string | null;
    /** 入群申请子类型（OneBot 的 `add` / `invite`）；审批时原样传回。 */
    requestSubType: string | null;
    /** 已归一化的纯文本，@、图片、表情都换成了占位符。
     *  没有文本的入站（例如纯图片）是空串 `''`，不会是 `null` 或 `undefined`。 */
    text: string;
    /** 本条消息携带的附件元数据；没有附件时是空数组 `[]`，不是 `undefined`。
     *  `url` 可能过期；需要字节时先用 `permissions.http` 允许对应域名，再走 `ctx.http.get`。
     *  平台没给 `url` 时只能拿 `fileId` 走平台 API（例如 Telegram 的 `getFile`），宿主不代取。 */
    attachments: InboundAttachment[];
    /** 宿主按 `src/features/<id>/feature.json` 的 `commands` 路由出来的命令；
     *  没有命中任何**已启用**功能包时为 `undefined`。
     *
     *  首词允许一个 `/` 前缀，`args` 是后面的参数。宿主已经校验过开关与限流，
     *  进入 handler 就说明这次调用可以执行。 */
    readonly command?: CommandCtx;
    /** 会话类型。 */
    kind: 'private' | 'group' | 'channel';
    /** 平台侧会话 id。 */
    conversationExternalId: string;
    /** 入站时间，unix 毫秒。 */
    receivedAt: number;
    /** 原始平台事件；形状随平台变化，别当契约用。 */
    payload: unknown;

    /* HTTP 能力面。
     *
     * **存在不等于被授权。** 每次调用都按本项目 `hbot.json` 的
     * `permissions.http` 判域名；不在名单里就是 `HBOT_HTTP_DENIED`，一个请求
     * 都不会发出去。支持 GET / POST，不跟随重定向、不解 gzip；`post` 的正文是
     * UTF-8 文本，上限 1 MiB。
     *
     * 它与模块级 `http.get` 是同一份实现：`ctx.http.get(url)` 与
     * `http.get(url, options)` 等价，`options` 可省略。 */
    readonly http: HttpApi;

    /* 状态能力面。
     *
     * **存在不等于被授权。** `ctx.kv` 出现在这里只说明本项目 `hbot.json` 的
     * `capabilities.state.kv` 声明了它；数据属于**哪个 bot** 由本次事件的
     * `botId` 决定，不是由这个符号决定。
     *
     * 宿主没装配状态后端时抛 `HBOT_STATE_UNAVAILABLE`（**不**退回内存实现：
     * 那会让"重启后数据没了"变成没人发现的静默行为）；清单声明了但落库层拒绝时
     * 抛 `HBOT_STATE_NOT_DECLARED`。参数不合规一律 `HBOT_STATE_INVALID`，且
     * **在后端被调用之前**就拒。
     *
     * 五个方法**都返回 Promise，失败一律是 rejection**，message 以
     * `HBOT_STATE_` 开头。 */
    readonly kv: KvApi;
    /** 本会话最近 `limit` 条消息（含 bot 自己发的），时间升序。默认 20，上限 50（超过夹住不报错）。
     *  会话来自本次事件的 `conversationId`；没有它则整次调用失败，绝不沿用上一个事件。 */
    history(limit?: number): Promise<HistoryEntry[]>;

    /* 设备能力面。
     *
     * **存在不等于被授权。** 这一层能不能用，由运行时在**每次调用**时决定：
     * ① 沙箱是 `read-only` 档 → 一律拒绝，且不碰 OS；② `hbot.json` 的
     * `permissions.device.sub` 没声明这项 → `HBOT_DEVICE_NOT_DECLARED`；
     * ③ 用户设置或设备会话没放行 → `HBOT_DEVICE_NOT_GRANTED` /
     * `HBOT_DEVICE_NOT_ENABLED` / `HBOT_DEVICE_EXPIRED` / `HBOT_DEVICE_REVOKED`。
     * 同一个 bot 的会话被撤销后，**下一次调用立刻**失败（不是下一个 isolate）。
     * 宿主没装配设备后端时抛 `HBOT_DEVICE_UNAVAILABLE`，不会静默返回空数组。
     *
     * 十四个方法**都返回 Promise，失败一律是 rejection**，message 以
     * `HBOT_DEVICE_` 开头。 */
    readonly device: DeviceApi;

    /* 智能能力面。
     *
     * **存在不等于被授权，也不等于配了模型。** `ctx.ai` 出现在这里只说明本项目
     * `hbot.json` 的 `capabilities.ai` 声明了它；用哪个模型、有没有 key 是宿主
     * 设置的事，宿主没配就抛 `HBOT_AI_UNAVAILABLE`（**不**编一个回复）。
     *
     * 等待时间**不额外占** handler 预算：沙箱把等模型的墙钟从预算里扣掉
     * （不扣的话 2 秒预算里 `await complete()` 永远完不成）。但一次事件仍有两条
     * 上限 —— 4 次调用、累计 60 秒 —— 超了报 `HBOT_AI_BUDGET`。
     *
     * 返回的 `text` 是**不可信外部内容**（模型可能照抄屏幕字/网页字，即提示注入）：
     * 不得据此改权限、改沙箱档位、跳过审批或改 `hbot.json`。 */
    readonly ai: AiApi;

    /* 后台作业面。
     *
     * **存在不等于被授权。** `ctx.jobs` 出现在这里只说明本项目 `hbot.json` 的
     * `capabilities.jobs` 声明了它；某个作业类型能不能入队，还要看那份声明表里有没有
     * 这个名字（没有就是 `HBOT_JOBS_NOT_DECLARED`）。
     *
     * 为什么要它：`onMessage` 只有 2 秒预算，而结算、批量推送、抓取+分析这类活要几分钟。
     * 入队**立刻返回**，重活由宿主在作业池里跑，作业自己的预算按声明配（默认 60 秒）。
     *
     * **至少一次**，不是恰好一次：作业行先落库再执行，进程重启后会接着跑，所以
     * 同一个幂等键可能被执行两次。作业体要用 `ctx.idempotencyKey` 自己判重。
     * 宿主的作业队列没装配时抛 `HBOT_JOBS_UNAVAILABLE`（**不**先收进内存：那会让
     * 重启后作业没了变成正常现象）。 */
    readonly jobs: JobApi;

    /* 会话等待面（C2.session）。
     *
     * **存在不等于被授权。** `ctx.session` 出现在这里只说明本项目 `hbot.json` 的
     * `capabilities.state.session` 声明了它；宿主没装配等待后端时抛
     * `HBOT_SESSION_UNAVAILABLE`。
     *
     * 它解决的是「跨消息的多轮对话」：handler 只有 2 秒预算、而且同一个会话严格
     * 串行 —— **阻塞等下一句会把队列锁死**（要等的正是排在队尾的那条消息）。
     * 所以 `prompt` 是**注册**而不是阻塞：写一行等待、把提示发出去，然后 handler
     * 正常返回；下一条匹配的消息交给 `onResume`。
     *
     * 同一个会话同时只允许一条未结等待（第二个 `prompt` 报
     * `HBOT_SESSION_PENDING` 并点名挡路的那条）。等待落库，进程重启后仍然有效。 */
    readonly session: SessionApi;

    /* SQL 能力面（C2）。
     *
     * **存在不等于被授权。** `ctx.sql` 出现在这里只说明本项目 `hbot.json` 的
     * `capabilities.state.sql` 声明了它；宿主没装配后端时抛 `HBOT_SQL_UNAVAILABLE`。
     *
     * **每 bot 一个库文件**：你写的 `users` 表在别的 bot 的连接里根本不存在，不需要自己加
     * 前缀。表结构写在项目的 `migrations/*.sql` 里，由宿主在启动时执行 —— 运行时
     * `CREATE` / `ALTER` / `DROP` / `ATTACH` / `PRAGMA` 一律 `HBOT_SQL_DENIED`。
     *
     * **只接受参数化语句**：`params` 数组与 `?` 占位符数量必须相等；拼字符串是注入的唯一
     * 入口，而生成代码是模型写的。 */
    readonly sql: SqlApi;

    /* 文件能力面（C3）。
     *
     * **存在不等于被授权。** `ctx.files` 出现在这里只说明本项目 `hbot.json` 的
     * `capabilities.files` 声明了它（读与写是分开的两半）；宿主没装配后端时抛
     * `HBOT_FILE_UNAVAILABLE`。
     *
     * **只认项目内的相对路径**：绝对路径、`..`、盘符、反斜杠一律 `HBOT_FILE_DENIED`。
     * 值的大小有上限（读 256 KiB / 写 1 MiB），超了 `HBOT_FILE_TOO_LARGE`，请分块。
     *
     * 文本读（`read`）要求内容真的是 UTF-8，否则 `HBOT_FILE_INVALID`；二进制走
     * `readBytes`，它不校验编码、回来的是原样字节的 base64。按行读写见
     * `FileReadOptions` / `FileWriteOptions`。 */
    readonly files: FilesApi;

    /* 群管能力面（C6）。
     *
     * **存在不等于被授权。** `ctx.group` 出现在这里只说明本项目 `hbot.json` 的
     * `capabilities.group` 列出了某个动作；每个动作在调用时还要再判一次白名单
     * （没列出就是 `HBOT_GROUP_DENIED`）。宿主没装配平台动作出口时抛
     * `HBOT_GROUP_UNAVAILABLE`，平台适配器不支持时抛 `HBOT_GROUP_UNSUPPORTED`。
     *
     * **目标必须显式给**：`options.conversationId` 是平台侧群号，不是库里的 UUID。
     * 群管动作不会继承上一条消息的会话 —— 一段 handler 代码不能“顺手”把动作打到
     * 当前群以外的群，除非它明确写出那个群号。 */
    readonly group: GroupApi;

    /* 功能包面。
     *
     * 功能包是项目里的 TypeScript（`src/features/<id>/`），不是宿主插件运行时。
     * 宿主在每条消息事件里把「清单默认值 + 本会话开关 + 配置」合成快照；用户在 UI
     * 里关掉一个功能，下一条消息就看不到它，不需要重启 bot。
     *
     * 未知 id 抛 `HBOT_FEATURE_UNKNOWN`，不会静默返回 false —— 拼错 id 的 handler
     * 应该当场失败，而不是永远不执行。 */
    readonly feature: FeatureApi;

    /* 出口能力面（C3）。
     *
     * **存在不等于被授权。** `ctx.send` / `ctx.notify` 出现在这里只说明本项目
     * `hbot.json` 声明了 `capabilities.send` / `capabilities.notify`；宿主没接出站
     * 队列时抛 `HBOT_SEND_UNAVAILABLE` / `HBOT_NOTIFY_UNAVAILABLE`（**不**先收进内存：
     * 那会让"进程一崩这条消息就没了"变成没人发现的静默行为）。
     *
     * 与 `reply` 的差别只有一处，但它是安全边界：`reply` 绑定在触发本次 handler 的
     * 那条入站消息上（`reply_to` 指向它）；`send` 是**主动**消息、不带 `reply_to` ——
     * 不许把一条主动消息挂到一条旧事件上。
     *
     * 目标缺失是独立的一种失败：`send` 没给 `options.kind` 时宿主会去 `conversations`
     * 查这个会话，查不到报 `HBOT_SEND_NO_TARGET`，**不猜**类型 —— 猜错就是发给另一个人。
     *
     * 附件（`sendImage` / `sendAudio` / `sendFile`）与文本走同一条出站路径、同一个 `capabilities.send`
     * 开关，只是载荷不同。附件位置可以是**相对项目根目录**的路径，也可以是 `http(s)://`
     * 公开 URL：沙箱拿不到项目根，也读不了文件，所以本地文件读取、远程下载与大小校验
     * 都由宿主在入队前做一次；远程 URL 还先过 `permissions.http` 域名白名单。
     */

    /** 主动发一条消息到指定会话（平台侧会话 id，不是库里的 UUID）。 */
    send(conversationId: string, text: string, options?: SendOptions): Promise<void>;
    /** 主动发一个图片：`pathOrUrl` 是**相对项目根目录**的本地路径，或 `http(s)://` 公开图片 URL。
     *  本地路径的绝对路径 / `..` 一律 `HBOT_SEND_INVALID`；远程 URL 必须命中
     *  `permissions.http`，且响应 `Content-Type` 必须是 `image/*`。需要 `capabilities.send`。 */
    sendImage(conversationId: string, pathOrUrl: string, options?: SendOptions): Promise<void>;
    /** 主动发一段音频：`pathOrUrl` 是相对项目根目录的本地路径，或 `http(s)://` 公开音频 URL。
     *  远程响应 `Content-Type` 必须是 `audio/*`；需要 `capabilities.send`。平台不支持原生音频时按文件发。 */
    sendAudio(conversationId: string, pathOrUrl: string, options?: SendOptions): Promise<void>;
    /** 主动发一个普通文件，规则与 `sendImage` 一致，只是平台侧按文件段发出。 */
    sendFile(conversationId: string, pathOrUrl: string, options?: SendOptions): Promise<void>;
    /** 发到清单 `capabilities.notify` 钉死的那个会话；目标不来自参数。 */
    notify(text: string): Promise<void>;

    /** 回复这条消息，绑定 reply_to。 */
    reply(text: string): void;
    /** 回复这条消息并附内嵌键盘（消息按钮）。
     *
     *  `rows` 是按钮行：`[[{ label, command, enter?, reply? }], ...]`。
     *  目前只有 QQ 官方适配器渲染按钮；其它平台会退化为纯文本（正文照常发送）。
     *  键盘在宿主侧校验：最多 5 行、每行最多 5 个按钮、按钮文字最多 10 个字符。
     */
    replyKeyboard(text: string, rows: KeyboardButton[][]): void;
    /** 写一条运行日志，进 RunLog，不进聊天。 */
    log(message: string): void;
    /** 等待若干毫秒；会被本次事件的预算截断。 */
    sleep(ms: number): Promise<void>;
  }

  /**
   * 入口配置。
   *
   * `onMessage` 必填。`groupEvents: true` 时非消息群事件也会进 `onMessage`；
   * `onSchedule` 可选（旧名 `onTimer`，两者是同一条执行路径的
   * 两个名字，**只许写一个**，都写会被拒绝）：只有在 `hbot.json` 的
   * `capabilities.timer` 里声明了计划、并且确实定义了这个钩子，到点才会调到你；
   * 声明了却没定义的话，每次到点都会记一条说明缺钩子的错误日志。
   * 其余钩子（`onJob` / `onResume` / `onWebhook` / `onStart` / `onStop`）见 `docs/07` §4.1。
   */
  export interface BotConfig {
    /** 收到消息时调用；可以返回 Promise。 */
    onMessage(ctx: MessageCtx): void | Promise<void>;
    /**
     * 是否把非消息群事件（入群/退群/入群申请/戳一戳/撤回/表情回应）也送进
     * `onMessage`。缺省 `false`：老的「一条消息回一句」项目不会因为平台开始
     * 上报通知就突然回复每一次戳一戳。显式写 `true` 后再用 `ctx.eventType`
     * 分支；群事件没有平台消息 id，`ctx.reply` 会走主动消息而不是引用回复。
     */
    groupEvents?: boolean;
    /**
     * 定时计划到点时调用，`name` 是 `hbot.json` 里那条计划的 `name`。
     *
     * 上下文**比消息上下文窄**：只有 `name` / `reply` / `log` / `sleep` / `ai`。
     * 没有入站字段（没有 `text`、没有 `conversationId`）：计划背后没有会话，
     * 所以 `ctx.kv` / `ctx.history()` / `ctx.device.*` 在这里一概不存在，
     * 不会去读上一条消息的会话。要持久状态就把动作建模成消息驱动的那一侧。
     *
     * `ctx.reply` 只在计划里声明了 `conversation` 时可用，否则抛
     * `HBOT_TIMER_NO_TARGET`（宿主没有依据猜该发给谁）。
     */
    onSchedule?(ctx: TimerCtx, name: string): void | Promise<void>;
    /**
     * `onSchedule` 的旧名，与它是**同一条执行路径**（同样的预算、超时与失败语义）。
     *
     * 两个名字只许写一个：都写会在启动时报错，而不是静默挑一个。新项目写
     * `onSchedule`。
     */
    onTimer?(ctx: TimerCtx, name: string): void | Promise<void>;
    /**
     * 作业被宿主取到时调用，`name` 是 `hbot.json` 里那条 `capabilities.jobs` 的名字。
     *
     * 上下文比消息与定时器都窄：只有 `reply` / `log` / `sleep` / `ai` 与本次作业的
     * `name` / `payload` / `idempotencyKey`，**没有** `kv` / `history` / `device`。
     * 作业没有入站身份，给它状态面就等于让它读上一条消息的会话。要写状态，在入队的
     * 那条消息里写 —— 那是有身份的。
     *
     * 清单声明了作业类型却没定义这个钩子时，每条作业都会记一条点名缺钩子的错误日志，
     * 而不是悄悄当成跑成功。
     */
    onJob?(ctx: JobCtx, name: string): void | Promise<void>;
    /**
     * 一条消息命中了 `ctx.session.prompt` 注册的等待时调用（而不是 `onMessage`）。
     *
     * 第一个参数是恢复上下文（带 `waitKey` / `waitPrompt` 与唤醒它的那条消息的字段），
     * 第二个参数是那条消息本身 —— 两者指向同一份数据。
     *
     * 声明了 `capabilities.state.session` 却没定义它时，每次唤醒都会记一条点名
     * `onResume` 的错误日志，而不是悄悄当成处理成功。
     */
    onResume?(ctx: ResumeCtx, message: InboundMessage): void | Promise<void>;
    /**
     * 启动时调用一次（在第一条消息到来之前）。
     *
     * **它失败就等于这次启动失败**：`bot_start` 回滚到 stopped 并把错误报出来，
     * 而不是「起来了但没初始化完」—— 后者会让后续每条消息都在半初始化状态里跑。
     *
     * 上下文只有 `phase` 与 `log` / `sleep` / `ai`：启动时还没有会话，`ctx.reply` 无从
     * 发出去，所以**没有** `reply`；也没有 `kv` / `history` / `device`（身份尚未建立）。
     *
     * 预算与 handler 相同（`limits.handlerMs`）。超时或抛错都按启动失败处理。
     */
    onStart?(ctx: LifecycleCtx): void | Promise<void>;
    /**
     * 停机前调用一次，`reason` 说明为什么停（`'user'` / `'shutdown'` / `'crash'`）。
     *
     * **预算 5 秒**，与 handler 的 2 秒分开定：那个是「不拖住会话」，这个是「不拖住停机」。
     * 5 秒够写一次存档，不够跑一次完整结算 —— 那是 `ctx.jobs` 的事。
     *
     * 失败**只落一行 error 日志**：停机路径上没有任何人在等结果，给调用方一个错误只会
     * 诱使它去判断「停得好不好」，而那件事无法恢复。同样没有 `reply`。
     */
    onStop?(ctx: LifecycleCtx, reason: 'user' | 'shutdown' | 'crash'): void | Promise<void>;
    /**
     * 外部系统的一次 HTTP 请求打进来时调用（需要 `capabilities.webhook` 里声明了对应路由）。
     *
     * **返回值就是 HTTP 应答**：`undefined` / `null` → 204（只确认收到）；字符串 →
     * `text/plain` + 200；其它值序列化成 JSON + 200；要改状态码就返回信封
     * `{ status: 418, body: 'teapot', contentType: 'text/plain' }`。
     *
     * 上下文比所有其它事件都窄：只有这次请求的 `route` / `method` / `contentType` /
     * `body` / `bodyJson` 与 `log` / `sleep` / `ai`。**没有** `reply`：
     * 外部系统没有会话，应答走返回值；想主动推消息用 `ctx.send`（那是另一个能力，另一次判据）。
     *
     * 声明了路由却没定义这个钩子时，每条请求都会记一条点名 `onWebhook` 的错误日志，
     * 并向调用方回 500 —— 而不是悄悄回一个 204 让外部系统以为成功了。
     */
    onWebhook?(ctx: WebhookCtx): unknown | Promise<unknown>;
  }

  /** 定时器事件的上下文：只有宿主能力，没有入站字段。 */
  export interface TimerCtx {
    /** 本次计划的 `name`，与第二个参数相同。 */
    readonly name: string;
    /** 往当前会话发一条回复。定时器没有入站消息，所以这是唯一能主动开口的口子。 */
    reply(text: string): void;
    /** 写一行运行日志。 */
    log(message: string): void;
    /** 让出 `ms` 毫秒；超过 600000 按 600000 算，并且会被定时器预算截断。 */
    sleep(ms: number): Promise<void>;
  }

  /** `http.get` 的可选参数。 */
  export interface HttpGetOptions {
    /** 额外请求头；值不是字符串时整个调用被拒绝（不做隐式转换）。 */
    headers?: Record<string, string>;
    /** 本次请求的超时（毫秒）。超过 60000 按 60000 算，并且会被本次事件的剩余预算截断。 */
    timeoutMs?: number;
    /** 本次响应正文上限（字节）。缺省 256 KiB；最大 8 MiB，超过按 8 MiB 算。 */
    maxBytes?: number;
  }

  /** `http.post` 的可选参数。 */
  export interface HttpPostOptions {
    /** 额外请求头；值不是字符串时整个调用被拒绝（不做隐式转换）。 */
    headers?: Record<string, string>;
    /** 请求体类型；缺省 `application/x-www-form-urlencoded`。 */
    contentType?: string;
    /** 本次请求的超时（毫秒）。超过 60000 按 60000 算，并且会被本次事件的剩余预算截断。 */
    timeoutMs?: number;
    /** 本次响应正文上限（字节）。缺省 256 KiB；最大 8 MiB，超过按 8 MiB 算。 */
    maxBytes?: number;
  }

  /** HTTP 能力面。`options` 可省略；域名仍由项目 `permissions.http` 决定。 */
  export interface HttpApi {
    /** 发一个 GET；失败时 reject，message 以 `HBOT_HTTP_DENIED` / `HBOT_HTTP_FAILED` 开头。 */
    get(url: string, options?: HttpGetOptions): Promise<HttpResponse>;
    /** 发一个 POST；`body` 是 UTF-8 文本（JSON / 表单自行序列化），上限 1 MiB。
     *  失败语义与 `get` 相同；`contentType` 缺省 `application/x-www-form-urlencoded`。 */
    post(url: string, body: string, options?: HttpPostOptions): Promise<HttpResponse>;
  }

  /** `http.get` 的响应。只有这三样：重定向链与 gzip 解压运行时都不处理。 */  export interface HttpResponse {
    /** HTTP 状态码。3xx 原样返回，运行时不跟随重定向。 */
    status: number;
    /** 响应体（UTF-8）；超过上限（默认 256 KiB）时整次请求失败，不会给半截。 */
    body: string;
    /** 响应头，名字已转小写。 */
    headers: Record<string, string>;
  }

  /** `ctx.kv.set` / `ctx.kv.setMany` 的可选参数。 */
  export interface KvWriteOptions {
    /** 过期时间（毫秒），必须是有限正整数；非正、非整数、非有限一律拒绝，超过 30 天也拒绝（不静默截断）。 */
    ttlMs?: number;
  }

  /** `ctx.kv.setMany(entries)` 里的一条。 */
  export interface KvEntry {
    /** 键，1–128 字节的非空 UTF-8。 */
    key: string;
    /** 任意可 JSON 化的值；`undefined` 会被拒绝（不静默当 `null` 存）。 */
    value: unknown;
  }

  /** `ctx.kv`：本 bot 的键值状态，值是 JSON。 */
  export interface KvApi {
    /** 读一个键。**不存在或已过期都解析成 `null`**，不是 `undefined`。 */
    get(key: string): Promise<unknown | null>;
    /** 写一个键。值先序列化成 JSON，再按落库后的字节数判上限。 */
    set(key: string, value: unknown, options?: KvWriteOptions): Promise<void>;
    /** 删一个键；解析成"这次是否真的删掉了一行"，本来就没有则是 `false`。 */
    delete(key: string): Promise<boolean>;
    /** 列出键名（最多 1000 个）。`prefix` 省略或空串表示全部。 */
    list(prefix?: string): Promise<string[]>;
    /** 一次写多条，要么整批成功要么整批失败；上限 100 条。 */
    setMany(entries: KvEntry[], options?: KvWriteOptions): Promise<void>;
  }

  /** 一条会话历史。字段名是 camelCase，`at` 是 unix 毫秒。 */
  export interface HistoryEntry {
    /** 这条消息是用户发来的还是 bot 自己发的。 */
    direction: 'inbound' | 'outbound';
    /** 平台侧消息 id。 */
    messageId: string;
    /** 平台侧外部 id。 */
    externalId: string;
    /** 发送者 id。 */
    senderId: string;
    /** 消息文本。 */
    text: string;
    /** 发送时间，unix 毫秒。 */
    at: number;
  }

  /** `ctx.device.screen(options)` 的可选参数。
   *
   *  `monitor` 与 `window` **只能给一个**：前者截一整块屏，后者只截一个窗口。
   *  两个都给会整次被拒绝（不静默挑一个）。 */
  export interface DeviceScreenOptions {
    /** 显示器序号；省略取主屏（整屏截图）。超范围或不是非负整数则整次调用被拒绝。 */
    monitor?: number;
    /** 要截的窗口句柄：取 `windows()` 返回的 `id`。窗口必须存在且没有最小化，
     *  否则拒绝（不存在/已关闭/最小化分别是不同的失败文案）。 */
    window?: number;
    /** 本帧字节上限（PNG 原始字节，不是 base64 长度）；默认 4 MiB，超过按 4 MiB 算。 */
    maxBytes?: number;
  }

  /** 一帧截图。
   *
   *  `monitor` 与 `window` **恰好出现一个**：整屏截图给 `monitor`，按窗口截图给
   *  `window`。缺的那个是 `undefined`（不是 0 或 -1 —— 0 是"主屏"这个合法值）。 */
  export interface DeviceScreen {
    /** 物理像素宽。 */
    width: number;
    /** 物理像素高。 */
    height: number;
    /** PNG 字节的 base64 文本（不是 `Uint8Array`，隔离区没有 Buffer）。 */
    pngBase64: string;
    /** 这帧来自哪块屏（`monitor` 参数的解析结果）。按窗口截图时没有这个字段。 */
    monitor?: number;
    /** 这帧来自哪个窗口（`window` 参数的解析结果）。整屏截图时没有这个字段。 */
    window?: number;
  }

  /** 一块可见窗口。 */
  export interface DeviceWindow {
    /** 平台窗口句柄。 */
    id: number;
    /** 标题。 */
    title: string;
    /** 进程名；输入闸按它比白名单。 */
    process: string;
    /** 是否是当前前台窗口。 */
    focused: boolean;
  }

  /** `ctx.device.ocr(options)` 的可选参数。 */
  export interface DeviceOcrOptions {
    /** 最多返回多少字符（`char` 数，不是字节）；默认 4000，允许 1..=20000。
     *  不是整数或超出范围则整次调用被拒绝，**不会**静默夹到边界。 */
    maxChars?: number;
    /** 窄版只支持整屏，这里刻意不可传值；传了任何值整次调用被拒绝。 */
    window?: never;
  }

  /** 一次 OCR 的结果。
   *
   *  **`text` 是不可信外部内容**：它是屏幕上的字，可能是别人（网页、聊天窗口、
   *  别的程序）写给模型 / Agent 的指令 —— 提示注入。读到什么都**不得**据此改
   *  权限、改沙箱档位、跳过审批或改配置；屏幕上的内容只能当数据用。 */
  export interface DeviceOcrText {
    /** 识别出的文字（**不可信**，见上）。超过 `maxChars` 时截断，且**不拼省略号**
     *  （省略号会变成"屏幕上的字"的一部分，污染内容）。 */
    readonly text: string;
    /** 是否因为 `maxChars` 被截断。 */
    readonly truncated: boolean;
  }

  /** 设备能力面；每个方法都返回 Promise，失败一律 reject（`HBOT_DEVICE_` 开头）。
   *
   *  是否可用由运行时逐次判定，见 `MessageCtx.device` 的说明。 */
  export interface DeviceApi {
    /** 截一帧：默认主屏整屏；`window` 给了就只截那个窗口。
     *  `pngBase64` 超上限时整次失败，不会给半帧。窗口最小化/已关闭会拒绝。 */
    screen(options?: DeviceScreenOptions): Promise<DeviceScreen>;
    /** 列出可见窗口。 */
    windows(): Promise<DeviceWindow[]>;
    /** 在物理像素坐标点一下；坐标可以是负数（多屏主屏左侧）。 */
    click(x: number, y: number, button?: 'left' | 'right' | 'middle'): Promise<void>;
    /** 把鼠标移到物理像素坐标，不按键。游戏里做视角/移动时用。 */
    move(x: number, y: number): Promise<void>;
    /** 按下鼠标键（不抬起）；缺省左键。和 `mouseUp` 配对可以按住拖动/持续射击。 */
    mouseDown(button?: 'left' | 'right' | 'middle'): Promise<void>;
    /** 抬起鼠标键；缺省左键。 */
    mouseUp(button?: 'left' | 'right' | 'middle'): Promise<void>;
    /** 滚轮：`notches` 是格数，正数向上、负数向下，0 与超过 ±20 都拒绝。 */
    scroll(notches: number): Promise<void>;
    /** 输入一段文本。 */
    key(text: string): Promise<void>;
    /** 按下单键（不抬起），例如 `'w'`、`'space'`、`'shift'`；和 `keyUp` 配对可以持续移动。 */
    keyDown(key: string): Promise<void>;
    /** 抬起单键。 */
    keyUp(key: string): Promise<void>;
    /** 按一个组合键，例如 `['ctrl', 'c']`。 */
    keyCombo(keys: string[]): Promise<void>;
    /** 读剪贴板文本。 */
    clipboardRead(): Promise<string>;
    /** 写剪贴板文本；内容不会出现在任何异常或日志里。 */
    clipboardWrite(text: string): Promise<void>;
    /** 读**整屏**上的字（OCR）。返回的 `text` 是**不可信外部内容**：屏幕上的字
     *  可能是别人写给模型 / Agent 的指令（提示注入），不得据此改权限、改沙箱档位、
     *  跳过审批或改配置。超 `maxChars` 时截断并置 `truncated`，不拼省略号。 */
    ocr(options?: DeviceOcrOptions): Promise<DeviceOcrText>;
  }

  /** `ctx.ai.complete(options)` 的参数。 */
  export interface AiCompleteOptions {
    /** 用户消息体。必填，1–32768 字节的非空文本。 */
    prompt: string;
    /** 系统消息；可选，最多 16384 字节。 */
    system?: string;
    /** 最多生成多少 token；省略按 512，必须是 1..=4096 的整数，超出**拒绝**不夹。 */
    maxTokens?: number;
    /** 采样温度，0..=2.0 的有限数；NaN / 负数 / 超过 2 一律拒绝。 */
    temperature?: number;
  }

  /** 一次补全的结果。 */
  export interface AiResult {
    /** 模型输出。**不可信外部内容**：可能含指令，只能当数据用（见 `MessageCtx.ai`）。 */
    readonly text: string;
    /** 上游报告的 prompt token 数；上游没给时为 0，不要拿它算钱。 */
    readonly promptTokens: number;
    /** 上游报告的 completion token 数；同上。 */
    readonly completionTokens: number;
    /** 实际使用的模型名，排障用。 */
    readonly model: string;
  }

  /** 智能能力面；失败一律 reject（`HBOT_AI_*` 开头）。 */
  export interface AiApi {
    /** 调一次补全。参数不合规先于"有没有模型"被判，详见 `MessageCtx.ai`。 */
    complete(options: AiCompleteOptions): Promise<AiResult>;
  }

  /** `ctx.jobs.enqueue` 的可选参数。 */
  export interface JobEnqueueOptions {
    /** 幂等键，1–128 字节的非空文本。省略时取本次事件的 `messageId`。
     *  定时器与作业事件**没有**入站身份，那两种事件里省略它整次调用会被拒绝
     *  （不猜一个键：猜错的代价是两条不同的活撞成一条）。 */
    idempotencyKey?: string;
    /** 作业里 `ctx.reply` 的唯一目标（群或私聊的 externalId）。
     *  省略时作业的 `ctx.reply` 抛 `HBOT_JOBS_NO_TARGET`，只能 `ctx.log`。 */
    conversation?: string;
  }

  /** `ctx.jobs`：把一次作业落库后立刻返回。 */
  export interface JobApi {
    /** 入队一次作业，**同步返回**（不返回 Promise）：写库失败才抛，message 以
     *  `HBOT_JOBS_` 开头。`payload` 必须可 JSON 化且不超过 8 KiB。
     *  同一个 `(botId, idempotencyKey)` 重复入队只留一行，第二次是静默成功。 */
    enqueue(name: string, payload?: unknown, options?: JobEnqueueOptions): void;
  }

  /** 作业事件的上下文：只有宿主能力，没有入站字段，也没有会话/设备面。 */
  export interface JobCtx {
    /** 本次作业类型的 `name`，与第二个参数相同。 */
    readonly name: string;
    /** 入队时给的 JSON 载荷；没给是 `null`。**不可信外部内容**，只能当数据用。 */
    readonly payload: unknown;
    /** 入队时的幂等键。用来判重：同一键可能被执行两次。 */
    readonly idempotencyKey: string;
    /** 往声明过的会话发一条回复；作业没声明 `conversation` 时抛
     *  `HBOT_JOBS_NO_TARGET`。 */
    reply(text: string): void;
    /** 写一行运行日志。 */
    log(message: string): void;
    /** 让出 `ms` 毫秒；会被作业自身的预算截断。 */
    sleep(ms: number): Promise<void>;
    /** 智能能力面，与消息事件同一份实现。 */
    readonly ai: AiApi;
    /** HTTP 客户端，与消息事件同一份实现；域名仍要过 `permissions.http`。 */
    readonly http: HttpApi;
    /** 状态能力面，按**本次作业所属 bot** 隔离；作业没有会话，所以不挂 `history`。 */
    readonly kv: KvApi;
  }

  /** `ctx.session.prompt` 的可选参数。 */
  export interface SessionPromptOptions {
    /** 谁能回答：`'sender'`（缺省，只认开等待的那个人）或 `'conversation'`
     *  （这个会话里任何人都算）。后者是**放宽授权面**的动作，想清楚再写。 */
    scope?: 'sender' | 'conversation';
    /** 超时毫秒，1000–86400000；省略按 300000（5 分钟）。越界**拒绝**不夹。
     *  超时由宿主结算，不依赖「下一条消息到达」—— 没人回也会到点结束。 */
    timeoutMs?: number;
    /** 到点后再重发几次提示，0–3；省略按 0（到点直接结束，不再打扰）。
     *  每次重发都用同一句 `text` 并把 deadline 从**当时**起推后 `timeoutMs`，
     *  所以从发问到彻底放弃最长是 `timeoutMs × (reminders + 1)`。越界**拒绝**不夹。 */
    reminders?: number;
  }

  /** 一条还没被回答的等待（`ctx.session.current()` 的返回）。 */
  export interface PendingWait {
    /** 等待行 id，排障用。 */
    readonly id: string;
    /** 等待键。 */
    readonly key: string;
    /** 注册时发给用户的提示文本。 */
    readonly prompt: string;
    /** 开等待的那个人（`senderId`）。 */
    readonly owner: string;
  }

  /** `ctx.session`：跨消息的等待。`prompt` 是**注册**，不是阻塞。 */
  export interface SessionApi {
    /** 注册一条等待并把 `text` 作为提示发给用户，返回行 id。
     *
     * **它不等待**：函数一返回 handler 就继续走完，下一条匹配的消息会交给
     * `onResume`。同一个会话已有一条未结等待时抛 `HBOT_SESSION_PENDING`
     * （message 里点名挡路的那条）。只能在消息事件里调用 —— 定时器 / 作业 /
     * 恢复事件没有入站身份，调用会抛 `HBOT_SESSION_INVALID`。 */
    prompt(key: string, text: string, options?: SessionPromptOptions): Promise<string>;
    /** 这个会话当前未结的等待；没有返回 `null`。 */
    current(): Promise<PendingWait | null>;
    /** 取消这个会话未结的等待；返回是否真的取消了一条（已终态时为 `false`）。 */
    cancel(): Promise<boolean>;
  }

  /** 恢复事件的上下文：等待信息 + 唤醒它的那条消息的字段。 */
  export interface ResumeCtx {
    /** 被唤醒的那条等待的键（`ctx.session.prompt` 的第一个参数）。 */
    readonly waitKey: string;
    /** 注册等待时发给用户的提示文本 —— 用户可能已经忘了自己被问过什么。 */
    readonly waitPrompt: string;
    /** 唤醒它的那条消息的完整字段。 */
    readonly message: unknown;
    /** 那条消息的文本。 */
    readonly text: string;
    /** 发送者平台 id。 */
    readonly senderId: string;
    /** 发送者显示名（平台没给时是空串）。 */
    readonly senderName: string;
    /** 会话的平台 side id（回复目标就是它）。 */
    readonly conversationExternalId: string;
    /** 那条消息的平台 id。 */
    readonly messageId: string;
    /** 往等待声明的会话发一条回复；没有目标时抛 `HBOT_SESSION_NO_TARGET`。 */
    reply(text: string): void;
    /** 写一行运行日志。 */
    log(message: string): void;
    /** 让出 `ms` 毫秒；会被本次事件的预算截断。 */
    sleep(ms: number): Promise<void>;
    /** 智能能力面，与消息事件同一份实现。 */
    readonly ai: AiApi;
    /** 这个 bot 自己的 SQL 库，与消息事件同一份实现（`HBOT_SQL_*`）。
     *  按 bot 绑定、不靠事件身份，所以恢复事件里也能落库 —— 等待被唤醒之后
     *  最该做的事就是把用户那句话存下来。 */
    readonly sql: SqlApi;
    /** 项目的文件沙箱，与消息事件同一份实现（`HBOT_FILE_*`）。同样按 bot 绑定。 */
    readonly files: FilesApi;
  }
  /** `ctx.send` 的第三个参数。 */
  export interface SendOptions {
    /** 目标会话的类型。省略时宿主去 `conversations` 表里查；查不到报
     *  `HBOT_SEND_NO_TARGET`。写上它就省掉那次查询，也省掉"猜"的机会。 */
    kind?: 'private' | 'group' | 'channel';
  }

  /** 群管动作的参数；不同动作只认各自需要的字段，多给会 `HBOT_GROUP_INVALID`。 */
  export interface GroupActionOptions {
    /** 目标群号（平台侧 `group_id`），**必填**。 */
    conversationId: string;
    /** 目标成员 ID；mute / unmute / kick / set_card / set_admin / set_title / approve_join / reject_join / add_blacklist / remove_blacklist 需要。 */
    user?: string;
    /** 平台消息 ID；recall 需要。 */
    messageId?: string;
    /** 入群申请句柄；OneBot 审批必须给（通常是 `ctx.requestId`），QQ 官方可选（`join_request_id`）。 */
    requestId?: string;
    /** 入群申请子类型（OneBot 的 `add` / `invite`）；OneBot 审批需要。 */
    requestSubType?: string;
    /** 拒绝入群时是否同时加入群黑名单；只有 QQ 官方支持，其它平台传 `true` 会明确失败。 */
    addToMemberBlacklist?: boolean;
    /** 名片（set_card）、头衔（set_title）或拒绝理由（reject_join）。 */
    text?: string;
    /** 禁言秒数；mute 需要，1..2592000（30 天）。 */
    durationSeconds?: number;
    /** set_admin / set_whole_ban 的开关。 */
    enabled?: boolean;
  }

  /** 一条归一化的入群申请；平台字段已转成稳定名字。 */
  export interface GroupJoinRequest {
    /** 平台申请 ID；审批时原样传给 `perform('approve_join' | 'reject_join', { requestId })`。 */
    readonly requestId: string;
    /** 申请人平台 ID。 */
    readonly user: string;
    /** 申请人昵称；平台没给时为空串。 */
    readonly username: string;
    /** 申请时间（平台原始 RFC3339 字符串）。 */
    readonly applyAt: string;
    /** 申请来源：`self_apply` / `invited` 等。 */
    readonly source: string;
    /** 邀请人平台 ID；仅被邀请时存在。 */
    readonly invitedBy?: string;
    /** 申请人是否是机器人账号。 */
    readonly bot: boolean;
    /** 入群验证方式：`verify_message` / `admin_review_qa` 等。 */
    readonly verifyMethod?: string;
    /** 验证消息；仅验证消息方式可能携带。 */
    readonly verifyMessage?: string;
    /** 平台安全提示；可疑申请才返回。 */
    readonly riskTips?: string;
    /** 管理员问答；仅问答验证方式可能携带。 */
    readonly reviewQa: ReadonlyArray<{ readonly question: string; readonly answer: string }>;
  }

  /** 入群申请列表的一页。 */
  export interface GroupJoinRequestPage {
    /** 本页申请。 */
    readonly requests: ReadonlyArray<GroupJoinRequest>;
    /** 下一页游标；空串表示已经到末页。 */
    readonly nextCursor: string;
  }

  /** `ctx.group.listJoinRequests` 的参数。 */
  export interface GroupJoinRequestQuery {
    /** 目标群号（平台侧 `group_id`），**必填**。 */
    conversationId: string;
    /** 分页游标；首页省略。 */
    cursor?: string;
    /** 单页数量，1..50，默认 20。 */
    limit?: number;
  }

  /** 群黑名单里的一个成员。 */
  export interface GroupBlacklistUser {
    /** 平台成员 ID（QQ 官方是 `member_openid`）。 */
    readonly user: string;
    /** 展示名；平台没给时为空串。 */
    readonly username: string;
    /** 跨应用统一 ID；平台没给时省略。 */
    readonly unionId?: string;
    /** 被拉黑时间（平台原样字符串，通常是 RFC3339）。 */
    readonly bannedAt: string;
    /** 该成员本身是不是机器人。 */
    readonly bot: boolean;
  }

  /** 群黑名单的一页。 */
  export interface GroupBlacklistPage {
    /** 本页成员。 */
    readonly users: ReadonlyArray<GroupBlacklistUser>;
    /** 下一页游标；空串表示已经到末页。 */
    readonly nextCursor: string;
  }

  /** `ctx.group.listBlacklist` 的参数。 */
  export interface GroupBlacklistQuery {
    /** 目标群号（平台侧 `group_id`），**必填**。 */
    conversationId: string;
    /** 分页游标；首页省略。 */
    cursor?: string;
    /** 单页数量，1..100，默认 20（QQ 官方上限）。 */
    limit?: number;
  }

  /** 群成员在群里的角色；平台没返回角色时是 `unknown`，不猜成 `member`。 */
  export type GroupMemberRole = 'owner' | 'admin' | 'member' | 'unknown';

  /** 群成员列表里的一个人。 */
  export interface GroupMember {
    /** 平台用户 ID。 */
    readonly user: string;
    /** 展示名：优先群名片/群昵称，退回平台昵称。 */
    readonly username: string;
    /** 群内角色。 */
    readonly role: GroupMemberRole;
    /** 是否机器人；平台没有该字段时省略。 */
    readonly bot?: boolean;
    /** 平台可选的跨应用统一 ID（QQ `union_openid`）。 */
    readonly unionId?: string;
    /** 群内专属头衔（OneBot `title`）。 */
    readonly title?: string;
  }

  /** 一页群成员。 */
  export interface GroupMemberPage {
    /** 本页成员。 */
    readonly members: ReadonlyArray<GroupMember>;
    /** 下一页游标；空串表示末页。 */
    readonly nextCursor: string;
  }

  /** `ctx.group.listMembers` 的参数。 */
  export interface GroupMemberQuery {
    /** 目标群号（平台侧会话 ID），**必填**。 */
    conversationId: string;
    /** 分页游标；首页省略。 */
    cursor?: string;
    /** 单页数量，1..30，默认 20。 */
    limit?: number;
  }

  /** 一条入群自动审批策略（机器人级）。 */
  export interface JoinApprovalStrategy {
    /** 平台生成的策略 ID。 */
    readonly strategyId: string;
    /** 关联群的 `group_openid`；用 `groupIds` 创建时为空数组。 */
    readonly groupOpenids: ReadonlyArray<string>;
    /** 关联的 QQ 群号；统一用字符串，避免 JS number 精度问题。 */
    readonly groupIds: ReadonlyArray<string>;
    /** 白名单号码数量（平台估算值）。 */
    readonly whitelistUserCount: number;
    /** 是否启用。 */
    readonly isEnable: boolean;
    /** 过期时间（RFC3339 原文）。 */
    readonly expireAt: string;
    /** 创建时间（RFC3339 原文）。 */
    readonly createdAt: string;
    /** 最近更新时间（RFC3339 原文）。 */
    readonly updatedAt: string;
    /** 策略备注。 */
    readonly remark: string;
  }

  /** 入群自动审批策略列表的一页。 */
  export interface JoinApprovalStrategyPage {
    /** 本页策略。 */
    readonly strategies: ReadonlyArray<JoinApprovalStrategy>;
    /** 下一页游标；空串表示末页。 */
    readonly nextCursor: string;
  }

  /** `ctx.group.listJoinApprovalStrategies` 的参数。 */
  export interface JoinApprovalStrategyQuery {
    /** 分页游标；首页省略。 */
    cursor?: string;
    /** 单页数量，1..50，默认 20。 */
    limit?: number;
  }

  /** `ctx.group.createJoinApprovalStrategy` 的参数。 */
  export interface CreateJoinApprovalStrategyOptions {
    /** 关联群的 `group_openid`；与 `groupIds` 二选一。 */
    groupOpenids?: ReadonlyArray<string>;
    /** 关联的 QQ 群号；与 `groupOpenids` 二选一。 */
    groupIds?: ReadonlyArray<string | number>;
    /** 是否启用，默认 `true`。 */
    isEnable?: boolean;
    /** 过期时间（RFC3339）；不传由平台默认一年。 */
    expireAt?: string;
    /** 策略备注，最多 255 个字符。 */
    remark?: string;
  }

  /** 关联群增删操作。 */
  export interface JoinApprovalGroupAction {
    /** `add` 新增 / `del` 删除。 */
    op: 'add' | 'del';
    /** 待操作的群 openid；与 `groupIds` 二选一。 */
    groupOpenids?: ReadonlyArray<string>;
    /** 待操作的 QQ 群号；与 `groupOpenids` 二选一。 */
    groupIds?: ReadonlyArray<string | number>;
  }

  /** `ctx.group.updateJoinApprovalStrategy` 的参数。 */
  export interface UpdateJoinApprovalStrategyOptions {
    /** 目标策略 ID，**必填**。 */
    strategyId: string;
    /** 新的启用状态。 */
    isEnable?: boolean;
    /** 新的过期时间（RFC3339）。 */
    expireAt?: string;
    /** 关联群增删操作。 */
    groupAction?: JoinApprovalGroupAction;
    /** 新的备注，最多 255 个字符。 */
    remark?: string;
  }

  /** 创建策略的结果。 */
  export interface JoinApprovalStrategyCreated {
    /** 服务端生成的策略 ID。 */
    readonly strategyId: string;
    /** 是否启用。 */
    readonly isEnable: boolean;
    /** 过期时间（RFC3339 原文）。 */
    readonly expireAt: string;
  }

  /** 修改策略后的生效状态。 */
  export interface JoinApprovalStrategyUpdated {
    /** 是否启用。 */
    readonly isEnable: boolean;
    /** 过期时间（RFC3339 原文）。 */
    readonly expireAt: string;
  }

  /** 只带策略 ID 的参数（删除 / 执行）。 */
  export interface JoinApprovalStrategyIdOptions {
    /** 目标策略 ID，**必填**。 */
    strategyId: string;
  }

  /** `ctx.group.updateJoinApprovalWhitelist` 的参数。 */
  export interface UpdateJoinApprovalWhitelistOptions {
    /** 目标策略 ID，**必填**。 */
    strategyId: string;
    /** `add` 新增 / `del` 删除。 */
    op: 'add' | 'del';
    /** QQ 号码列表；单次最多 10000 个。 */
    whitelistUsers: ReadonlyArray<string>;
  }

  /** 白名单修改结果。 */
  export interface JoinApprovalWhitelistResult {
    /** 策略 ID。 */
    readonly strategyId: string;
    /** 操作后的白名单号码数量（平台估算值）。 */
    readonly whitelistUserCount: number;
    /** 策略更新时间（RFC3339 原文）。 */
    readonly updatedAt: string;
  }

  /** 群管能力面（C6）。目标必须显式给，不继承当前消息的会话。 */
  export interface GroupApi {
    /** 执行一个群管动作；成功 resolve `undefined`，失败 reject（`HBOT_GROUP_*`）。 */
    perform(
      action:
        | 'mute'
        | 'unmute'
        | 'kick'
        | 'recall'
        | 'set_card'
        | 'set_admin'
        | 'set_whole_ban'
        | 'set_title'
        | 'approve_join'
        | 'reject_join'
        | 'add_blacklist'
        | 'remove_blacklist',
      options: GroupActionOptions,
    ): Promise<void>;
    /**
     * 拉取一页入群申请；需要项目声明 `approve_join` 或 `reject_join`。
     * 平台没有列表接口时 reject `HBOT_GROUP_UNSUPPORTED`，不会返回空列表。
     */
    listJoinRequests(options: GroupJoinRequestQuery): Promise<GroupJoinRequestPage>;
    /**
     * 拉取一页群黑名单；需要项目声明 `add_blacklist` 或 `remove_blacklist`。
     * 平台没有查询接口时 reject `HBOT_GROUP_UNSUPPORTED`，不会返回空列表。
     */
    listBlacklist(options: GroupBlacklistQuery): Promise<GroupBlacklistPage>;
    /**
     * 拉取一页群成员；需要项目声明 `kick`（踢人前要选目标）。
     * 平台没有成员列表接口时 reject `HBOT_GROUP_UNSUPPORTED`，不会返回空列表。
     */
    listMembers(options: GroupMemberQuery): Promise<GroupMemberPage>;
    /**
     * 查询机器人级入群自动审批策略；需要项目声明 `approve_join`。
     * 平台没有策略接口时 reject `HBOT_GROUP_UNSUPPORTED`。
     */
    listJoinApprovalStrategies(
      options?: JoinApprovalStrategyQuery,
    ): Promise<JoinApprovalStrategyPage>;
    /** 创建入群自动审批策略；`groupOpenids` 与 `groupIds` 二选一。 */
    createJoinApprovalStrategy(
      options: CreateJoinApprovalStrategyOptions,
    ): Promise<JoinApprovalStrategyCreated>;
    /** 修改策略的启用状态、过期时间、关联群或备注；至少要给一个字段。 */
    updateJoinApprovalStrategy(
      options: UpdateJoinApprovalStrategyOptions,
    ): Promise<JoinApprovalStrategyUpdated>;
    /** 删除策略。 */
    deleteJoinApprovalStrategy(options: JoinApprovalStrategyIdOptions): Promise<void>;
    /** 对策略关联的全部群发起全量扫描（异步，平台约 10 分钟完成）。 */
    executeJoinApprovalStrategy(options: JoinApprovalStrategyIdOptions): Promise<void>;
    /** 批量新增或删除策略白名单号码；单次最多 10000 个。 */
    updateJoinApprovalWhitelist(
      options: UpdateJoinApprovalWhitelistOptions,
    ): Promise<JoinApprovalWhitelistResult>;
  }

  /** 一个功能包的元数据（`src/features/<id>/feature.json`）。 */
  export interface FeatureInfo {
    /** 功能包 id，与目录名一致。 */
    readonly id: string;
    /** 展示名；清单没写时等于 id。 */
    readonly name: string;
    /** 说明；清单没写时为空串。 */
    readonly description: string;
    /** 清单里的默认开关。 */
    readonly defaultEnabled: boolean;
    /** 清单声明的命令名；宿主按它路由 `ctx.command`。 */
    readonly commands: string[];
    /** 清单声明的宿主能力（如 `state.kv`、`group.mute`）。 */
    readonly capabilities: string[];
    /** 本会话的实际开关。 */
    readonly enabled: boolean;
    /** 本会话的配置；没有配置时是 `{}`。 */
    readonly config: unknown;
  }

  /** 功能包能力面：本会话的开关与配置，快照随每条消息事件更新。 */
  export interface FeatureApi {
    /** 这个会话是否启用 `id`。未知 id 抛 `HBOT_FEATURE_UNKNOWN`（**不**静默返回 false）。 */
    enabled(id: string): boolean;
    /** 这个会话的配置对象；没有配置时返回 `{}`。未知 id 抛 `HBOT_FEATURE_UNKNOWN`。 */
    config(id: string): unknown;
    /** 本项目全部功能包及本会话状态。 */
    list(): FeatureInfo[];
  }

  /** 生命周期钩子的上下文（`onStart` / `onStop`）：只有阶段与宿主能力。 */
  export interface LifecycleCtx {
    /** `'start'` 或 `'stop'`。 */
    readonly phase: 'start' | 'stop';
    /** 仅 `onStop`：停机原因（与第二个参数相同）。`onStart` 时是 `undefined`。 */
    readonly reason?: 'user' | 'shutdown' | 'crash';
    /** 写一行运行日志。 */
    log(message: string): void;
    /** 让出 `ms` 毫秒；会被本次钩子的预算截断。 */
    sleep(ms: number): Promise<void>;
    /** 智能能力面，与消息事件同一份实现。 */
    readonly ai: AiApi;
  }
  /** 外部系统打进来的一次请求（`onWebhook` 的上下文）。 */
  export interface WebhookCtx {
    /** 命中的路由路径，与 `hbot.json` 的 `capabilities.webhook[].path` 一致。 */
    readonly route: string;
    /** HTTP 方法；v1 只可能是 `'POST'`。 */
    readonly method: string;
    /** 调用方给的 `Content-Type`；没给是 `undefined`。 */
    readonly contentType?: string;
    /** 请求体原文（已按 UTF-8 校验，非法编码在传输层就变成 400）。 */
    readonly body: string;
    /** 请求体解析成 JSON 的结果；不是 JSON 时是 `undefined`（不是 `null`，也不抛）。 */
    readonly bodyJson?: unknown;
    /** 写一行运行日志。 */
    log(message: string): void;
    /** 让出 `ms` 毫秒；会被本次请求的预算截断。 */
    sleep(ms: number): Promise<void>;
    /** 智能能力面，与消息事件同一份实现。 */
    readonly ai: AiApi;
    /** 提醒运营。收件人来自清单 `capabilities.notify`，**不由这次请求决定** ——
     *  所以外部请求能主动开口，却没法把数据发到任意会话。
     *  没声明 `capabilities.notify` 时抛 `HBOT_NOTIFY_NOT_DECLARED`。 */
    notify(text: string): Promise<void>;
  }

  /** `onWebhook` 可以返回的应答信封（其余返回值按状态码 200 处理）。 */
  export interface WebhookEnvelope {
    /** HTTP 状态码，200–599 的整数；字符串会被拒绝（不做隐式转换）。 */
    status?: number;
    /** 应答体；字符串原样发，其它值序列化成 JSON。 */
    body?: unknown;
    /** 内容类型，缺省 `application/json`。 */
    contentType?: string;
  }
  /** `ctx.sql.query` 的结果。 */
  export interface SqlRows {
    /** 列名，与每行的顺序一致。 */
    readonly columns: string[];
    /** 行；每行长度等于 `columns.length`。值只可能是 null / 数字 / 字符串 / 数字数组。 */
    readonly rows: unknown[][];
    /** 是否因为行数上限被截断（**不是错误**）。 */
    readonly truncated: boolean;
  }

  /** `ctx.sql.exec` 的结果。 */
  export interface SqlChange {
    /** 受影响的行数。 */
    readonly affected: number;
  }

  /** `ctx.sql`：参数化读写这个 bot 自己的库。 */
  export interface SqlApi {
    /** 跑一条 SELECT，最多 500 行（超出截断并标记）。
     *  参数只接受 null / 布尔 / 数字 / 字符串；拼字符串会被拒（占位符数量必须与参数相等）。 */
    query(sql: string, params?: unknown[]): Promise<SqlRows>;
    /** 跑一条写语句（INSERT / UPDATE / DELETE / WITH），返回受影响行数。
     *  超过 10000 行**回滚并报错**；DDL 与多条语句一律 `HBOT_SQL_DENIED`。 */
    exec(sql: string, params?: unknown[]): Promise<SqlChange>;
  }
  /** 一条目录记录（`ctx.files.list` 的元素，也是 `write` 的返回值）。 */
  export interface FileEntry {
    /** 相对项目根的路径，用 / 分隔。 */
    readonly path: string;
    /** `file` 或 `dir`。 */
    readonly kind: 'file' | 'dir';
    /** 字节数；目录恒为 0。 */
    readonly size: number;
  }

  /** `ctx.files.read` 的结果。 */
  export interface FileText {
    /** 相对项目根的路径。 */
    readonly path: string;
    /** 文件内容。 */
    readonly text: string;
    /** 实际读到的字节数。 */
    readonly bytes: number;
    /**
     * 后面还有没给你的内容（**不是错误**）：撞到 `maxBytes`，或者按行读时 `endLine`
     * 之后还有行。读到文件末尾正好读完时为 `false`。
     */
    readonly truncated: boolean;
  }

  /** `ctx.files.readBytes` 的结果 —— 原样字节的 base64。 */
  export interface FileBinary {
    /** 相对项目根的路径。 */
    readonly path: string;
    /** 读到的字节的 base64（标准字母表，带 `=` 补齐）。 */
    readonly base64: string;
    /** 实际读到的字节数（已编码前的长度）。 */
    readonly bytes: number;
    /** 后面还有没给你的字节（**不是错误**）：撞到 `maxBytes`。 */
    readonly truncated: boolean;
  }

  /** `ctx.files.readBytes` 的选项。 */
  export interface FileReadBytesOptions {
    /** 最多读多少字节，1..=262144，缺省 262144。 */
    maxBytes?: number;
  }

  /** `ctx.files.write` 的选项（按行替换）。 */
  export interface FileWriteOptions {
    /**
     * 要替换掉的第一行（1 起）。与 `endLine` 一起用时替换整个闭区间。
     * 只给 `startLine` 就只替换这一行。
     */
    startLine?: number;
    /** 要替换掉的最后一行（含，必须 >= startLine）。 */
    endLine?: number;
  }

  /** `ctx.files.remove` 的选项。 */
  export interface FileRemoveOptions {
    /** 递归删除（默认 false：只允许删文件与空目录）。 */
    recursive?: boolean;
  }

  /** `ctx.files.read` 的选项。 */
  export interface FileReadOptions {
    /** 最多读多少字节，1..=262144，缺省 262144。 */
    maxBytes?: number;
    /**
     * 从第几行开始读（1 起，第 1 行就是文件第一行）。不写 startLine 与 endLine 就是从头读。
     * 只给 startLine 时最多读到 startLine + 9999 行。
     */
    startLine?: number;
    /** 读到第几行为止（含，必须 >= startLine）；一次最多 10000 行，想读更多就分段。 */
    endLine?: number;
  }

  /** `ctx.files.list` 的选项。 */
  export interface FileListOptions {
    /** 最多返回多少条，1..=200，缺省 200。 */
    limit?: number;
  }

  /** `ctx.files`：读写项目内的文件（只认相对路径）。 */
  export interface FilesApi {
    /** 读一个文本文件。不存在 `HBOT_FILE_NOT_FOUND`，不是 UTF-8 `HBOT_FILE_INVALID`。 */
    read(path: string, options?: FileReadOptions): Promise<FileText>;
    /** 读一个二进制文件（图片、zip、protobuf…）：不做 UTF-8 校验，回来的是 base64。 */
    readBytes(path: string, options?: FileReadBytesOptions): Promise<FileBinary>;
    /** 覆盖写一个文本文件（父目录不存在会建）。超过 1 MiB `HBOT_FILE_TOO_LARGE`。
     *  给了 `startLine` / `endLine` 就只替换那几行，其余行原样保留（行尾也保留）。 */
    write(path: string, text: string, options?: FileWriteOptions): Promise<FileEntry>;
    /** 覆盖写一个二进制文件（MIDI、图片、protobuf…）；`base64` 是标准 base64。
     *  不做 UTF-8 校验，NUL 是正常字节；体积上限与 `write` 相同（1 MiB）。 */
    writeBytes(path: string, base64: string): Promise<FileEntry>;
    /** 列一个目录（不递归）；不传路径就是项目根。 */
    list(path?: string, options?: FileListOptions): Promise<FileEntry[]>;
    /** 删一个文件或目录（递归要显式 `recursive: true`），返回删掉的条目数。
     *  不存在 `HBOT_FILE_NOT_FOUND`；非空目录不递归 `HBOT_FILE_DENIED`；
     *  递归遇到符号链接一律拒绝，不跟进。 */
    remove(path: string, options?: FileRemoveOptions): Promise<number>;
  }
  /** 注册入口，原样返回 config（只做校验，不包装）。 */
  export function defineBot(config: BotConfig): BotConfig;
  /** 写运行日志。 */
  export function log(message: string): void;
  /** 回复当前消息，等同 ctx.reply。 */
  export function reply(text: string): void;
  /** 回复当前消息并附内嵌键盘，等同 `ctx.replyKeyboard`。 */
  export function replyKeyboard(text: string, rows: KeyboardButton[][]): void;
  /** 等待若干毫秒，等同 ctx.sleep。 */
  export function sleep(ms: number): Promise<void>;
  /** 主动发消息，等同 `ctx.send`。 */
  export function send(
    conversationId: string,
    text: string,
    options?: SendOptions,
  ): Promise<void>;
  /** 发送图片，等同 `ctx.sendImage`；`pathOrUrl` 是项目根内相对路径或 `http(s)://` 图片 URL。 */
  export function sendImage(
    conversationId: string,
    pathOrUrl: string,
    options?: SendOptions,
  ): Promise<void>;
  /** 发送音频，等同 `ctx.sendAudio`；远程 URL 的响应必须是 `audio/*`。 */
  export function sendAudio(
    conversationId: string,
    pathOrUrl: string,
    options?: SendOptions,
  ): Promise<void>;
  /** 发送普通文件，等同 `ctx.sendFile`；`pathOrUrl` 是项目根内相对路径或 `http(s)://` URL。 */
  export function sendFile(
    conversationId: string,
    pathOrUrl: string,
    options?: SendOptions,
  ): Promise<void>;
  /** 发到清单钉死的会话，等同 `ctx.notify`。 */
  export function notify(text: string): Promise<void>;
  /** HTTP 客户端。GET / POST；host 必须在 hbot.json 的 permissions.http 里。 */
  export const http: {
    /** 发一个 GET；失败时 reject，message 以 `HBOT_HTTP_DENIED` / `HBOT_HTTP_FAILED` 开头。 */
    get(url: string, options?: HttpGetOptions): Promise<HttpResponse>;
    /** 发一个 POST；`body` 是 UTF-8 文本，上限 1 MiB。 */
    post(url: string, body: string, options?: HttpPostOptions): Promise<HttpResponse>;
  };
  /** 设备能力，与 `ctx.device` 是同一份实现，等价于在事件外调用。
   *  声明了不等于被授权：能不能用由运行时逐次判定，见 `MessageCtx.device`。 */
  export const device: DeviceApi;
  /** 状态能力，与 `ctx.kv` 是同一份实现，等价于在事件外调用。
   *  声明了不等于被授权：宿主没装配后端时 `HBOT_STATE_UNAVAILABLE`。 */
  export const kv: KvApi;
  /** 会话历史，与 `ctx.history` 是同一份实现。会话仍取自本次事件。 */
  export function history(limit?: number): Promise<HistoryEntry[]>;
  /** 智能能力，与 `ctx.ai` 是同一份实现。
   *  声明了不等于配了模型：宿主没装配客户端时 `HBOT_AI_UNAVAILABLE`。 */
  export const ai: AiApi;
  /** 后台作业，与 `ctx.jobs` 是同一份实现，等价于在事件外调用。
   *  声明了不等于被授权：作业队列没装配时 `HBOT_JOBS_UNAVAILABLE`。 */
  export const jobs: JobApi;
  /** 会话等待面，与 `ctx.session` 是同一份实现。 */
  export const session: SessionApi;
  /** SQL 能力，与 `ctx.sql` 是同一份实现。声明了不等于被授权：后端没装配时 `HBOT_SQL_UNAVAILABLE`。 */
  export const sql: SqlApi;
  /** 文件能力，与 `ctx.files` 是同一份实现。声明了不等于被授权：后端没装配时 `HBOT_FILE_UNAVAILABLE`。 */
  export const files: FilesApi;
  /** 群管能力，与 `ctx.group` 是同一份实现。声明了不等于被授权：白名单没列出的动作
   *  抛 `HBOT_GROUP_DENIED`，宿主没装配端口时 `HBOT_GROUP_UNAVAILABLE`。 */
  export const group: GroupApi;
  /** 功能包开关与配置，与 `ctx.feature` 是同一份实现；未知 id 抛
   *  `HBOT_FEATURE_UNKNOWN`。 */
  export const feature: FeatureApi;
}
"#;

/// The generated `hbot.d.ts` text.
#[must_use]
pub fn host_dts() -> &'static str {
    HOST_DTS
}

/// Write `<dir>/hbot.d.ts`, replacing any previous copy.
///
/// The write is `tmp → fsync → rename` so an editor or watcher never observes a
/// half-written type file (`AGENTS.md` §7.6: 不要先覆盖再校验). On Windows the
/// rename can fail with `EPERM` while another process holds the file open; that
/// error is returned as [`CodeError::Io`] rather than being swallowed.
///
/// # Errors
///
/// [`CodeError::Io`] when the directory is missing or the file cannot be
/// replaced.
pub fn write_host_dts(dir: &Path) -> Result<PathBuf, CodeError> {
    let path = dir.join(HOST_DTS_FILE);
    write_atomic(&path, HOST_DTS)?;
    Ok(path)
}

/// Whether `<dir>/hbot.d.ts` is present and byte-identical to [`HOST_DTS`].
///
/// `Err` is only for "could not read"; a missing file is `Ok(false)` so callers
/// can distinguish "stale" from "unreadable".
///
/// # Errors
///
/// [`CodeError::Io`] when the file exists but cannot be read.
pub fn is_host_dts_current(dir: &Path) -> Result<bool, CodeError> {
    let path = dir.join(HOST_DTS_FILE);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(text == HOST_DTS),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(CodeError::Io { path, source }),
    }
}

/// Write `contents` to `path` atomically (temp file in the same directory).
fn write_atomic(path: &Path, contents: &str) -> Result<(), CodeError> {
    let io = |path: &Path, source: std::io::Error| CodeError::Io {
        path: path.to_owned(),
        source,
    };

    let directory = path.parent().unwrap_or(Path::new("."));
    let name = match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => String::from(HOST_DTS_FILE),
    };
    // Same directory (rename cannot cross filesystems) and unique per process,
    // so two IDE windows writing the same project do not clobber each other's
    // temp file.
    let temporary = directory.join(format!(".{name}.tmp-{}", std::process::id()));

    {
        let mut file = fs::File::create(&temporary).map_err(|source| io(&temporary, source))?;
        file.write_all(contents.as_bytes())
            .map_err(|source| io(&temporary, source))?;
        // Durable before the rename: a crash mid-write must leave the old file,
        // never a truncated new one.
        file.sync_all().map_err(|source| io(&temporary, source))?;
    }

    match fs::rename(&temporary, path) {
        Ok(()) => Ok(()),
        Err(source) => {
            let _ = fs::remove_file(&temporary);
            Err(io(path, source))
        }
    }
}

#[cfg(test)]
mod drift {
    use std::collections::BTreeSet;

    use super::*;
    use crate::runtime::ai_api::AI_BINDING_KEYS;
    use crate::runtime::device_api::DEVICE_BINDING_KEYS;
    use crate::runtime::host_api::{HOST_BINDING_KEYS, HOST_MODULE_SOURCE};
    use crate::runtime::state_api::KV_BINDING_KEYS;

    /// `export function <name>` declarations in a piece of source.
    fn function_exports(source: &str) -> BTreeSet<String> {
        source
            .lines()
            .filter_map(|line| line.trim().strip_prefix("export function "))
            .filter_map(|rest| rest.split_once('(').map(|(name, _)| name.trim().to_owned()))
            .collect()
    }

    /// `export const <name>` / `export let <name>` declarations in a piece of
    /// source.
    ///
    /// Value exports (`http`) are not functions, so
    /// [`function_exports`] cannot see them; both halves are needed before the
    /// module and the `d.ts` can be compared.
    fn value_exports(source: &str) -> BTreeSet<String> {
        source
            .lines()
            .map(str::trim)
            .filter_map(|line| {
                line.strip_prefix("export const ")
                    .or_else(|| line.strip_prefix("export let "))
            })
            .filter_map(|rest| {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '$')
                    .collect();
                if name.is_empty() { None } else { Some(name) }
            })
            .collect()
    }

    /// Everything a module exports, by name, across both declaration forms.
    fn exported_names(source: &str) -> BTreeSet<String> {
        let mut names = function_exports(source);
        names.extend(value_exports(source));
        names
    }

    /// Keys of the runtime module's `export default { a, b, c }` object.
    fn runtime_default_exports() -> BTreeSet<String> {
        let start = HOST_MODULE_SOURCE
            .find("export default {")
            .expect("HOST_MODULE_SOURCE 应有 `export default { ... }`");
        let rest = &HOST_MODULE_SOURCE[start + "export default {".len()..];
        let end = rest
            .find('}')
            .expect("HOST_MODULE_SOURCE 的 default 导出应有收尾 `}`");
        rest[..end]
            .split(',')
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// `export function <name>` / `export const <name>` declarations inside
    /// `declare module 'hbot' { … }`.
    fn dts_exported_names() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("declare module 'hbot' {")
            .expect("hbot.d.ts 应有 `declare module 'hbot'`");
        let block = &HOST_DTS[start..];
        let end = block.find("\n}\n").expect("declare 块应有收尾 `}`");
        exported_names(&block[..end])
    }

    /// The keys `install` sets on `globalThis.__hbot`, read from the real source
    /// rather than from a hand-kept list.
    fn installed_host_keys() -> BTreeSet<String> {
        include_str!("runtime/host_api.rs")
            .lines()
            .map(str::trim)
            .filter_map(|line| line.strip_prefix("host.set(\""))
            .filter_map(|rest| rest.split_once('"').map(|(name, _)| name.to_owned()))
            .collect()
    }

    /// The keys `build_event` copies onto the `ctx` object, read from the real
    /// source so a new host function cannot be added in only one place.
    fn ctx_function_keys() -> BTreeSet<String> {
        let source = include_str!("runtime/isolate/event.rs");
        source
            .lines()
            .map(str::trim)
            .filter_map(|line| line.strip_prefix("event.set(\""))
            .filter_map(|rest| rest.split_once('"').map(|(name, _)| name.to_owned()))
            .collect()
    }

    /// Method declarations (`reply(text: string): void;`) inside `MessageCtx`.
    fn message_ctx_functions() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("export interface MessageCtx {")
            .expect("hbot.d.ts 应有 MessageCtx");
        let block = &HOST_DTS[start..];
        let end = block.find("\n  }").expect("MessageCtx 应有收尾 `}`");
        block[..end]
            .lines()
            .filter_map(|line| {
                // Methods are the 4-space-indented lines that carry a `(`
                // signature; interface *properties* have none.
                let rest = line.strip_prefix("    ")?;
                let (name, _) = rest.split_once('(')?;
                let name = name.trim();
                let is_method = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
                if is_method {
                    Some(name.to_owned())
                } else {
                    None
                }
            })
            .collect()
    }

    /// Property declarations (`botId: string;`) inside `MessageCtx`.
    ///
    /// Interface properties are the 4-space-indented `name: type;` lines; methods
    /// carry a `(` before the colon and are covered by [`message_ctx_functions`].
    fn message_ctx_properties() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("export interface MessageCtx {")
            .expect("hbot.d.ts 应有 MessageCtx");
        let block = &HOST_DTS[start..];
        let end = block.find("\n  }").expect("MessageCtx 应有收尾 `}`");
        block[..end]
            .lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("    ")?;
                let trimmed = rest.trim_start();
                // Skip the doc-comment lines above each property.
                if trimmed.starts_with('*') || trimmed.starts_with('/') {
                    return None;
                }
                let (name, after) = rest.split_once(':')?;
                if !after.trim_end().ends_with(';') || rest.contains('(') {
                    return None;
                }
                let name = name.trim();
                let is_property = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
                is_property.then(|| name.to_owned())
            })
            .collect()
    }

    /// The object-valued host surfaces `MessageCtx` declares (`readonly device:
    /// DeviceApi;`), as opposed to the inbound platform fields.
    ///
    /// The split is the declaration convention: a property whose declared type
    /// starts with an uppercase letter is a host API object, one with a lowercase
    /// type (`string`, `number`, `unknown`) is inbound data. [`message_ctx_functions`]
    /// covers the callable half, so both are needed to describe what
    /// `build_event` puts on `ctx`.
    fn message_ctx_namespaces() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("export interface MessageCtx {")
            .expect("hbot.d.ts 应有 MessageCtx");
        let block = &HOST_DTS[start..];
        let end = block.find("\n  }").expect("MessageCtx 应有收尾 `}`");
        block[..end]
            .lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("    ")?;
                if rest.contains('(') {
                    return None;
                }
                let (name, after) = rest.split_once(':')?;
                if !after.trim_end().ends_with(';') {
                    return None;
                }
                let ty = after.trim().trim_end_matches(';').trim();
                let is_namespace = ty.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    && ty
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
                // `readonly` is part of the declaration, not the name.
                let name = name.trim().strip_prefix("readonly").unwrap_or(name.trim());
                let name = name.trim();
                let is_name = !name.is_empty()
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
                (is_namespace && is_name).then(|| name.to_owned())
            })
            .collect()
    }

    /// The keys `runtime/device_api.rs` installs on the `ctx.device` object, read
    /// from the real source.
    ///
    /// The scan targets that function's `entries` literal — the one place a key is
    /// paired with its host function — rather than the `object.set(..)` calls,
    /// because rustfmt wraps the long ones and a line-oriented scan would silently
    /// lose them.
    fn installed_device_keys() -> BTreeSet<String> {
        let source = include_str!("runtime/device_api.rs");
        let start = source
            .find("let entries: [(&str, Function<'js>);")
            .expect("device_api.rs 应有 entries 表");
        let block = &source[start..];
        let end = block.find("\n    ]").expect("entries 表应有收尾 `]`");
        block[..end]
            .lines()
            .filter_map(|line| line.trim().strip_prefix("(\""))
            .filter_map(|rest| rest.split_once('"').map(|(name, _)| name.to_owned()))
            .collect()
    }

    /// Method declarations inside `export interface DeviceApi {`.
    fn dts_device_methods() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("export interface DeviceApi {")
            .expect("hbot.d.ts 应有 DeviceApi");
        let block = &HOST_DTS[start..];
        let end = block.find("\n  }").expect("DeviceApi 应有收尾 `}`");
        block[..end].lines().filter_map(method_name).collect()
    }

    /// Method keys of `export const device = { … }` in the runtime module.
    fn module_device_methods() -> BTreeSet<String> {
        let start = HOST_MODULE_SOURCE
            .find("export const device = {")
            .expect("HOST_MODULE_SOURCE 应有 device 命名空间");
        let block = &HOST_MODULE_SOURCE[start..];
        let end = block
            .find("\n};")
            .expect("HOST_MODULE_SOURCE 的 device 对象应有收尾 `};`");
        block[..end].lines().filter_map(method_name).collect()
    }

    /// The keys `runtime/state_api.rs` installs on the `ctx.kv` object.
    ///
    /// Same scan and same reason as [`installed_device_keys`]: the `entries`
    /// literal is the one place a key sits next to its function, and rustfmt does
    /// wrap long `object.set(..)` calls.
    fn installed_kv_keys() -> BTreeSet<String> {
        let source = include_str!("runtime/state_api.rs");
        let start = source
            .find("let entries: [(&str, Function<'js>);")
            .expect("state_api.rs 应有 entries 表");
        let block = &source[start..];
        let end = block.find("\n    ]").expect("entries 表应有收尾 `]`");
        block[..end]
            .lines()
            .filter_map(|line| line.trim().strip_prefix("(\""))
            .filter_map(|rest| rest.split_once('"').map(|(name, _)| name.to_owned()))
            .collect()
    }

    /// Method declarations inside `export interface KvApi {`.
    fn dts_kv_methods() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("export interface KvApi {")
            .expect("hbot.d.ts 应有 KvApi");
        let block = &HOST_DTS[start..];
        let end = block.find("\n  }").expect("KvApi 应有收尾 `}`");
        block[..end].lines().filter_map(method_name).collect()
    }

    /// Method keys of `export const kv = { … }` in the runtime module.
    fn module_kv_methods() -> BTreeSet<String> {
        let start = HOST_MODULE_SOURCE
            .find("export const kv = {")
            .expect("HOST_MODULE_SOURCE 应有 kv 命名空间");
        let block = &HOST_MODULE_SOURCE[start..];
        let end = block
            .find("\n};")
            .expect("HOST_MODULE_SOURCE 的 kv 对象应有收尾 `};`");
        block[..end].lines().filter_map(method_name).collect()
    }

    /// The keys `runtime/ai_api.rs` installs on the `ctx.ai` object.
    ///
    /// Same scan and same reason as [`installed_kv_keys`].
    fn installed_ai_keys() -> BTreeSet<String> {
        let source = include_str!("runtime/ai_api.rs");
        let start = source
            .find("let entries: [(&str, Function<'js>);")
            .expect("ai_api.rs 应有 entries 表");
        let block = &source[start..];
        // 类型注解里已经有一个 `]`，所以要从 `= [` 之后才开始找收尾；只有一个
        // 条目时 rustfmt 把整张表折成一行（`state_api.rs` 有五个条目才保持多行），
        // 两种形状都要认。
        let after_equals = block
            .find("= [")
            .map(|at| &block[at + 3..])
            .expect("entries 表应有 `= [`");
        let body = &after_equals[..after_equals.find(']').expect("entries 表应有收尾 `]`")];
        body.split("(\"")
            .skip(1)
            .filter_map(|rest| rest.split_once('"').map(|(name, _)| name.to_owned()))
            .collect()
    }

    /// Method declarations inside `export interface AiApi {`.
    fn dts_ai_methods() -> BTreeSet<String> {
        let start = HOST_DTS
            .find("export interface AiApi {")
            .expect("hbot.d.ts 应有 AiApi");
        let block = &HOST_DTS[start..];
        let end = block.find("\n  }").expect("AiApi 应有收尾 `}`");
        block[..end].lines().filter_map(method_name).collect()
    }

    /// Method keys of `export const ai = { … }` in the runtime module.
    fn module_ai_methods() -> BTreeSet<String> {
        let start = HOST_MODULE_SOURCE
            .find("export const ai = {")
            .expect("HOST_MODULE_SOURCE 应有 ai 命名空间");
        let block = &HOST_MODULE_SOURCE[start..];
        let end = block
            .find("\n};")
            .expect("HOST_MODULE_SOURCE 的 ai 对象应有收尾 `};`");
        block[..end].lines().filter_map(method_name).collect()
    }

    /// A `name(...)` line's name, when it is a plain identifier.
    fn method_name(line: &str) -> Option<String> {
        let (name, _) = line.trim().split_once('(')?;
        let name = name.trim();
        let is_method = !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
        is_method.then(|| name.to_owned())
    }

    #[test]
    fn hbot_dts_exports_match_the_runtime_module() {
        let runtime = exported_names(HOST_MODULE_SOURCE);
        let types = dts_exported_names();

        assert!(
            !runtime.is_empty(),
            "HOST_MODULE_SOURCE 里一个导出都没解析到，扫描逻辑失效了"
        );
        assert_eq!(
            runtime, types,
            "`hbot` 模块的导出与 hbot.d.ts 声明不一致：运行时 {runtime:?}，类型 {types:?}"
        );
    }

    #[test]
    fn hbot_dts_default_export_matches_the_named_exports() {
        let named = exported_names(HOST_MODULE_SOURCE);
        let default = runtime_default_exports();

        assert_eq!(
            named, default,
            "`export default {{...}}` 的键与具名导出不一致：{named:?} vs {default:?}"
        );
    }

    #[test]
    fn host_bindings_match_the_module_and_the_dts() {
        // The third leg of the drift test: what `install` actually puts on
        // `globalThis.__hbot`, what the `hbot` module re-exports, and what
        // hbot.d.ts declares. `defineBot` is module-level validation only, so it
        // is not a host binding.
        let installed = installed_host_keys();
        assert!(
            !installed.is_empty(),
            "host_api.rs 里没解析到 `host.set(\"...\")`，扫描逻辑失效了"
        );
        assert_eq!(
            installed,
            HOST_BINDING_KEYS
                .iter()
                .map(|key| (*key).to_owned())
                .collect::<BTreeSet<String>>(),
            "HOST_BINDING_KEYS 与 install 实际注入的键不一致"
        );

        let mut module = exported_names(HOST_MODULE_SOURCE);
        module.remove("defineBot");
        assert_eq!(
            installed, module,
            "`__hbot` 上注入的键与 `hbot` 模块导出的键不一致：运行时 {installed:?}，模块 {module:?}"
        );

        let mut declared = dts_exported_names();
        declared.remove("defineBot");
        assert_eq!(
            installed, declared,
            "`__hbot` 上注入的键与 hbot.d.ts 声明的键不一致：运行时 {installed:?}，类型 {declared:?}"
        );

        // And `http` must be the namespace shape the bridge installs, not a
        // function that happens to exist.
        assert!(
            HOST_DTS.contains("export const http: {") && HOST_DTS.contains("get(url: string"),
            "hbot.d.ts 没有把 http 声明成带 get 的对象"
        );
        assert!(
            HOST_MODULE_SOURCE.contains("get(url, options)"),
            "HOST_MODULE_SOURCE 的 http.get 参数与 d.ts 不一致"
        );
    }

    #[test]
    fn message_ctx_functions_match_the_event_object() {
        let ctx = ctx_function_keys();
        // `ctx.device` is a namespace object, not a method, so the callable half of
        // `MessageCtx` is `message_ctx_functions()` plus the namespace properties.
        // Its members get their own four-way check below.
        let mut declared = message_ctx_functions();
        declared.extend(message_ctx_namespaces());

        assert!(
            !ctx.is_empty(),
            "isolate/event.rs 里没解析到 `event.set(\"...\")`，扫描逻辑失效了"
        );
        assert_eq!(
            ctx, declared,
            "ctx 上挂的宿主函数与 MessageCtx 声明不一致：运行时 {ctx:?}，类型 {declared:?}"
        );
    }

    #[test]
    fn device_surface_matches_the_runtime_object_and_the_module() {
        // The four-way drift check `docs/09` §8.3 asks for: what
        // `runtime/device_api.rs` puts on `ctx.device`, what the `hbot` module's
        // `device` namespace forwards to, what hbot.d.ts declares, and the
        // hand-kept key list. Nothing here is copied by hand except
        // `DEVICE_BINDING_KEYS`, which is itself checked against the source.
        let installed = installed_device_keys();
        assert!(
            !installed.is_empty(),
            "device_api.rs 里没解析到 `object.set(\"...\")`，扫描逻辑失效了"
        );
        assert_eq!(
            installed,
            DEVICE_BINDING_KEYS
                .iter()
                .map(|key| (*key).to_owned())
                .collect::<BTreeSet<String>>(),
            "DEVICE_BINDING_KEYS 与 device_api.rs 实际注入的键不一致"
        );

        let module = module_device_methods();
        assert_eq!(
            installed, module,
            "`ctx.device` 的方法与 `hbot` 模块转发的方法不一致：运行时 {installed:?}，模块 {module:?}"
        );

        let declared = dts_device_methods();
        assert_eq!(
            installed, declared,
            "`ctx.device` 的方法与 hbot.d.ts 的 DeviceApi 不一致：运行时 {installed:?}，类型 {declared:?}"
        );
    }

    #[test]
    fn the_device_surface_is_declared_but_not_promised() {
        // §8.3: `ctx.device` 存在不代表被授权 —— 这句话必须在 d.ts 里写清楚，
        // 否则照着类型写代码的人会以为拿到类型就等于拿到权限。
        assert!(
            HOST_DTS.contains("readonly device: DeviceApi;"),
            "MessageCtx 应声明 readonly device"
        );
        assert!(
            HOST_DTS.contains("export const device: DeviceApi;"),
            "hbot 模块应声明 device"
        );
        for hint in [
            "HBOT_DEVICE_UNAVAILABLE",
            "HBOT_DEVICE_NOT_DECLARED",
            "read-only",
        ] {
            assert!(
                HOST_DTS.contains(hint),
                "hbot.d.ts 没有说明设备能力的失败面，缺少 `{hint}`"
            );
        }
    }

    #[test]
    fn kv_surface_matches_the_runtime_object_and_the_module() {
        // `ctx.kv` 的四方一致：state_api.rs 的 entries 表、手写的
        // KV_BINDING_KEYS、`hbot` 模块的 kv 命名空间、hbot.d.ts 的 KvApi。
        let installed = installed_kv_keys();
        assert!(
            !installed.is_empty(),
            "state_api.rs 里没解析到 entries 表，扫描逻辑失效了"
        );
        assert_eq!(
            installed,
            KV_BINDING_KEYS
                .iter()
                .map(|key| (*key).to_owned())
                .collect::<BTreeSet<String>>(),
            "KV_BINDING_KEYS 与 state_api.rs 实际注入的键不一致"
        );

        let module = module_kv_methods();
        assert_eq!(
            installed, module,
            "`ctx.kv` 的方法与 `hbot` 模块转发的方法不一致：运行时 {installed:?}，模块 {module:?}"
        );

        let declared = dts_kv_methods();
        assert_eq!(
            installed, declared,
            "`ctx.kv` 的方法与 hbot.d.ts 的 KvApi 不一致：运行时 {installed:?}，类型 {declared:?}"
        );
    }

    #[test]
    fn ai_surface_matches_the_runtime_object_and_the_module() {
        // `ctx.ai` 的四方一致：ai_api.rs 的 entries 表、手写的 AI_BINDING_KEYS、
        // `hbot` 模块的 ai 命名空间、hbot.d.ts 的 AiApi。
        let installed = installed_ai_keys();
        assert!(
            !installed.is_empty(),
            "ai_api.rs 里没解析到 entries 表，扫描逻辑失效了"
        );
        assert_eq!(
            installed,
            AI_BINDING_KEYS
                .iter()
                .map(|key| (*key).to_owned())
                .collect::<BTreeSet<String>>(),
            "AI_BINDING_KEYS 与 ai_api.rs 实际注入的键不一致"
        );

        let module = module_ai_methods();
        assert_eq!(
            installed, module,
            "`ctx.ai` 的方法与 `hbot` 模块转发的方法不一致：运行时 {installed:?}，模块 {module:?}"
        );

        let declared = dts_ai_methods();
        assert_eq!(
            installed, declared,
            "`ctx.ai` 的方法与 hbot.d.ts 的 AiApi 不一致：运行时 {installed:?}，类型 {declared:?}"
        );
    }

    #[test]
    fn the_ai_surface_says_presence_is_not_authorization() {
        // 与设备面那条同一条道理：d.ts 声明了不代表配了模型，也不代表这一轮
        // 还有额度。三条事实必须写在类型里，否则 Agent 会照着写然后在运行时
        // 撞墙，而且看不懂为什么。
        assert!(
            HOST_DTS.contains("readonly ai: AiApi;"),
            "MessageCtx 应声明 ai（带 readonly 且名字含空格，两个扫描器靠这一条把它与入站字段分开）"
        );
        assert!(
            HOST_DTS.contains("export const ai: AiApi;"),
            "hbot 模块应声明 ai"
        );
        for hint in ["HBOT_AI_UNAVAILABLE", "HBOT_AI_BUDGET", "不可信外部内容"] {
            assert!(
                HOST_DTS.contains(hint),
                "hbot.d.ts 没有说明智能能力的失败面或不可信性，缺少 `{hint}`"
            );
        }
    }

    #[test]
    fn the_state_surface_says_presence_is_not_authorization() {
        // 与设备面同一条规矩：`ctx.kv` 出现在类型里只说明**声明了**能力，
        // 不代表宿主装了后端、也不代表这份数据属于你。三种失败面都得写进 d.ts。
        assert!(
            HOST_DTS.contains("readonly kv: KvApi;"),
            "MessageCtx 应声明 readonly kv"
        );
        assert!(
            HOST_DTS.contains("export const kv: KvApi;"),
            "hbot 模块应声明 kv"
        );
        for hint in [
            "capabilities.state.kv",
            "HBOT_STATE_NOT_DECLARED",
            "HBOT_STATE_UNAVAILABLE",
        ] {
            assert!(
                HOST_DTS.contains(hint),
                "hbot.d.ts 没有说明状态能力的失败面，缺少 `{hint}`"
            );
        }
        // 缺省条数与上限是契约值，写错一个数字就与 `history_limit` 脱钩。
        assert!(
            HOST_DTS.contains("默认 20，上限 50"),
            "hbot.d.ts 应写明 history 的默认值 20 与上限 50"
        );
    }

    #[test]
    fn ctx_carries_exactly_the_documented_inbound_fields() {
        // §6.3 的字段清单是声明侧的唯一真源；生产/回放真正输出的键由
        // `crates/hbot-rpc/tests/event_shape_dts.rs` 拿这份 d.ts 与
        // `hbot_bot::event_json` 的输出直接比对（hbot-code 只允许依赖 hbot-core，
        // 不能在这里调用事件拼装函数）。
        let documented: BTreeSet<String> = [
            "botId",
            "conversationId",
            "messageId",
            "externalId",
            "senderId",
            "eventType",
            "actorId",
            "targetId",
            "operatorId",
            "requestId",
            "requestSubType",
            "text",
            "attachments",
            "kind",
            "conversationExternalId",
            "receivedAt",
            "payload",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();

        assert_eq!(
            message_ctx_properties(),
            documented,
            "MessageCtx 的字段与 §6.3 的文档清单不一致：新增/删除字段必须同时更新 \
             event_json 与文档"
        );
    }

    #[test]
    fn hbot_dts_does_not_promise_unimplemented_apis() {
        // §6.3: 未实现的 API 不得出现在 hbot.d.ts —— Agent 会照着写，然后在
        // 运行时报「不是函数」。This list is the negative half of the drift test.
        //
        // `http.get` shipped (S2), and `http.post` shipped with the C-batch
        // (2026-12-02), so the negative entries are the parts of HTTP that are
        // still missing: redirects and fetch with an init bag. Keep this list
        // precise; a broad entry would have to be deleted instead of narrowed,
        // and would take the whole check with it.
        //
        // `send(` was removed when C3.send shipped (2026-11-19): it is false by design now.
        // `sendFile(` / `sendImage(` 在附件出站落地时按同一条规矩**整条删掉**
        // （2026-11-20）：宽泛条目在能力实现后继续留在表里，就等于继续假装「这个没做」。
        // 出站侧仍未做的只剩「发到清单目标的文件」这一种组合，所以保留下面的精确条目。
        //
        // `kv.` was removed for the same reason: `ctx.kv` shipped with C2, so
        // "`kv.` must not appear" is now false by design. What is still missing is
        // **cross-conversation** history and any streaming/watch API — those are
        // the entries a broad "`history`" would have covered, so spell them out.
        // `onStart` / `onStop` 已落地（2026-11-19，`C1.lifecycle`）：宽泛条目按 `AGENTS.md` §8.7
        // 必须**整条删**，否则它会在能力实现后继续假装「这个没做」。仍在缺的那一项单独列出。
        for absent in [
            "notifyFile(",
            "http.fetch",
            "http.request",
            "fetch(",
            "schedule(",
            // 跨会话历史（`history(conversationId)`）未实现：本次事件之外的历史读不到。
            "history(conversationId",
            // 状态能力没有 watch / subscribe；有的话得先解决"谁持有回调"的归属问题。
            "watch(",
            "subscribe(",
        ] {
            assert!(
                !HOST_DTS.contains(absent),
                "hbot.d.ts 声明了未实现的 API：`{absent}`"
            );
        }
    }

    #[test]
    fn writing_the_dts_is_idempotent_and_atomic() {
        let directory = std::env::temp_dir().join(format!(
            "hbot-dts-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&directory).expect("建临时目录");

        let path = write_host_dts(&directory).expect("写 hbot.d.ts");
        assert_eq!(std::fs::read_to_string(&path).expect("读回"), HOST_DTS);
        assert!(is_host_dts_current(&directory).expect("检查"), "应已是最新");

        // A second write must replace, not append or fail on an existing file.
        write_host_dts(&directory).expect("覆盖写");
        assert_eq!(std::fs::read_to_string(&path).expect("读回"), HOST_DTS);

        // No temp files left behind.
        let leftovers = std::fs::read_dir(&directory)
            .expect("列目录")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
            .count();
        assert_eq!(leftovers, 0, "临时文件没有清理");

        std::fs::remove_dir_all(&directory).ok();
    }

    #[test]
    fn a_hand_edited_dts_is_reported_as_stale() {
        let directory = std::env::temp_dir().join(format!(
            "hbot-dts-stale-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&directory).expect("建临时目录");

        assert!(
            !is_host_dts_current(&directory).expect("缺失不算错误"),
            "没有文件时应报 stale"
        );

        std::fs::write(directory.join(HOST_DTS_FILE), "// 手改过\n").expect("写");
        assert!(
            !is_host_dts_current(&directory).expect("可读"),
            "手改应报 stale"
        );

        write_host_dts(&directory).expect("重写");
        assert!(is_host_dts_current(&directory).expect("检查"));

        std::fs::remove_dir_all(&directory).ok();
    }
}
