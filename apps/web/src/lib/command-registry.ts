/**
 * Web 侧命令注册表：每个 UI 命令到核心 wire 命令的**唯一静态映射**。
 *
 * 这里只描述协议，不实现业务；`ipc-mock.ts` 仍是独立的内存后端（它模拟行为，
 * 不是 wire 适配层）。`ipc-tauri.ts` 的通用分支直接读这张表，只有真正需要
 * 改形状的命令才留 `custom` 分支：
 *
 * - `data`：成功必须带 `data`，空 `data` 视为壳层与契约不一致；
 * - `void`：成功就是 `data: null`（启停、删除、审批、断点同步等）；
 * - `custom`：需要本地递归、哈希缓存、返回值归一或字段裁剪，不能通用转发。
 *
 * 为什么要有这张表：命令散在两个 switch 里时，"某条命令只在 mock 接上、桌面端
 * 漏了"只会在真机验收时暴露（2026-11-27 的 `agent_sessions` 就是这样）。现在
 * `satisfies { [K in CommandType]: CommandSpec<K> }` 在编译期要求每条 UI 命令都有
 * 落点；`WireTypeFor<K>` 把 UI 名按规则归一（`. / -` → `_`），只有少数例外走
 * `WireAliases`。归一后不是合法 wire 名就是 `never`，所以 `bot.start` 写成
 * `bot_stop` 这种“入参形状一样、命令串了”的错误也会在 `tsc` 失败。
 *
 * 表里 `app_info` 由设置页“关于”消费；`UNUSED_WIRE_COMMANDS` 为空。
 * `ALL_WIRE_COMMANDS_COVERED` 会把"新 wire 命令既没接、也没登记为未使用"变成
 * 类型错误，逼着这里显式决定。
 *
 * `COMMAND_INPUTS_MATCH_WIRE` / `COMMAND_OUTPUTS_MATCH_WIRE` 再把手写的
 * `CommandInputs` / `CommandOutputs` 与生成物对齐：wire 字段改名、增删或成功形状
 * 从 data 变 void 时，`tsc --noEmit` 直接失败。
 */

import type { Command as WireCommand } from '../generated'
import type { CommandInputs, CommandOutputs, CommandType } from './ipc'

/** 通用转发的成功形状。 */
export type CommandWireMode = 'data' | 'void' | 'custom'

/** `workspace.tree` 这类 UI 名和 wire 名不同名的少数例外。 */
type WireAliases = {
  'workspace.tree': 'file_list'
  'fs.read': 'file_read'
  'fs.write': 'file_write'
  deviceStatus: 'device_status'
  deviceGrant: 'device_grant'
  deviceRevoke: 'device_revoke'
  deviceRequest: 'device_request'
  deviceSettingsGet: 'device_settings_get'
  deviceSettingsSet: 'device_settings_set'
  replaySaveFixture: 'replay_save_fixture'
  fixtureRun: 'fixture_run'
}

/** `bot.start` → `bot_start`、`debug.set-breakpoints` → `debug_set_breakpoints`。 */
type NormalizeWireName<K extends string> = K extends `${infer Head}.${infer Tail}`
  ? NormalizeWireName<`${Head}_${Tail}`>
  : K extends `${infer Head}-${infer Tail}`
    ? NormalizeWireName<`${Head}_${Tail}`>
    : K

/**
 * 一条 UI 命令对应哪条生成物 wire 命令。
 *
 * 有例外时先查 `WireAliases`；其余按名字规则归一。归一后不是合法 wire 名就是 `never`，
 * 这样 `wire` 写错会直接让 `satisfies` 失败，而不是靠入参形状碰巧相似通过。
 */
type WireTypeFor<K extends CommandType> = K extends keyof WireAliases
  ? WireAliases[K]
  : NormalizeWireName<K> extends WireCommand['type']
    ? NormalizeWireName<K>
    : never

/** 该 wire 命令的入参键；`nullable` 只能从这些键里选，拼错会直接报类型错误。 */
type WireArgKeys<K extends CommandType> = keyof Omit<
  Extract<WireCommand, { type: WireTypeFor<K> }>,
  'type'
> &
  string

/** 一条 UI 命令的 wire 落点。 */
export interface CommandSpec<K extends CommandType> {
  /** 核心 `Command` 的判别字段。 */
  readonly wire: WireTypeFor<K>
  /** 成功时的返回形状；`custom` 由 `ipc-tauri.ts` 专门处理。 */
  readonly mode: CommandWireMode
  /** 该命令的 wire 可选字段：命令对象没给时显式补 `null`。 */
  readonly nullable?: readonly WireArgKeys<K>[]
}

/**
 * 111 条 UI 命令的 wire 表。
 *
 * 顺序按 `CommandInputs` 的命令表来，便于对照；新增命令时先在这里登记，
 * 类型检查会指出 `ipc-tauri.ts` / `ipc-mock.ts` 还缺哪一边。
 */
export const COMMAND_SPECS = {
  'workspace.tree': { wire: 'file_list', mode: 'custom' },
  'fs.read': { wire: 'file_read', mode: 'custom' },
  'fs.write': { wire: 'file_write', mode: 'custom' },
  'file.create': { wire: 'file_create', mode: 'custom' },
  'file.rename': { wire: 'file_rename', mode: 'void' },
  'file.delete': { wire: 'file_delete', mode: 'void' },
  'search.start': { wire: 'search_start', mode: 'void' },
  'search.cancel': { wire: 'search_cancel', mode: 'void' },
  diagnostics: { wire: 'diagnostics', mode: 'data' },
  'bot.list': { wire: 'bot_list', mode: 'data' },
  'bot.runtime': { wire: 'bot_runtime', mode: 'data' },
  'bot.profile': { wire: 'bot_profile', mode: 'data' },
  'bot.roleplay': { wire: 'bot_roleplay', mode: 'data' },
  'bot.roleplay-save': { wire: 'bot_roleplay_save', mode: 'data', nullable: ['baseHash'] },
  'bot.roleplay-backups': { wire: 'bot_roleplay_backups', mode: 'data' },
  'bot.roleplay-restore': { wire: 'bot_roleplay_restore', mode: 'data' },
  'bot.roleplay-card-create': {
    wire: 'bot_roleplay_card_create',
    mode: 'data',
    nullable: ['baseHash'],
  },
  'bot.roleplay-import': {
    wire: 'bot_roleplay_import',
    mode: 'data',
    nullable: ['baseHash'],
  },
  'bot.roleplay-export': {
    wire: 'bot_roleplay_export',
    mode: 'data',
  },
  'bot.chat': { wire: 'bot_chat', mode: 'data' },
  'bot.session-list': { wire: 'bot_session_list', mode: 'data' },
  'bot.session-create': {
    wire: 'bot_session_create',
    mode: 'data',
    nullable: ['title', 'greeting'],
  },
  'bot.session-get': { wire: 'bot_session_get', mode: 'data' },
  'bot.session-chat': { wire: 'bot_session_chat', mode: 'data' },
  'bot.session-regenerate': { wire: 'bot_session_regenerate', mode: 'data' },
  'bot.session-rename': { wire: 'bot_session_rename', mode: 'data' },
  'bot.session-delete': { wire: 'bot_session_delete', mode: 'data' },
  'bot.persona-set': { wire: 'bot_persona_set', mode: 'data', nullable: ['baseHash'] },
  'bot.manifest-set': { wire: 'bot_manifest_set', mode: 'data', nullable: ['baseHash'] },
  'bot.create': { wire: 'bot_create', mode: 'data', nullable: ['platform', 'profile', 'connection', 'baseHash'] },
  'bot.update': { wire: 'bot_update', mode: 'data', nullable: ['name', 'platform', 'profile', 'connection', 'baseHash'] },
  'bot.delete': { wire: 'bot_delete', mode: 'void', nullable: ['baseHash'] },
  bot_autostart_set: { wire: 'bot_autostart_set', mode: 'data', nullable: ['baseHash'] },
  'bot.profile-set': { wire: 'bot_profile_set', mode: 'data', nullable: ['baseHash'] },
  'bot.secret-set': { wire: 'bot_secret_set', mode: 'data' },
  'bot.secret-status': { wire: 'bot_secret_status', mode: 'data' },
  'bot.model-test': { wire: 'bot_model_test', mode: 'data' },
  app_info: { wire: 'app_info', mode: 'data' },
  host_process: { wire: 'host_process', mode: 'data' },
  adapter_list: { wire: 'adapter_list', mode: 'data' },
  'bot.start': { wire: 'bot_start', mode: 'void' },
  'bot.stop': { wire: 'bot_stop', mode: 'void' },
  bot_conversations: { wire: 'bot_conversations', mode: 'data' },
  project_features: { wire: 'project_features', mode: 'data' },
  bot_features: { wire: 'bot_features', mode: 'data' },
  bot_feature_set: { wire: 'bot_feature_set', mode: 'data' },
  bot_feature_reset: { wire: 'bot_feature_reset', mode: 'data' },
  bot_feature_defaults: { wire: 'bot_feature_defaults', mode: 'data' },
  bot_feature_default_set: { wire: 'bot_feature_default_set', mode: 'data' },
  bot_feature_default_reset: { wire: 'bot_feature_default_reset', mode: 'data' },
  bot_history: { wire: 'bot_history', mode: 'data' },
  bot_inject: { wire: 'bot_inject', mode: 'void' },
  bot_jobs: { wire: 'bot_jobs', mode: 'data' },
  bot_job_retry: { wire: 'bot_job_retry', mode: 'data' },
  bot_job_cancel: { wire: 'bot_job_cancel', mode: 'data' },
  bot_waits: { wire: 'bot_waits', mode: 'data' },
  bot_tickets: { wire: 'bot_tickets', mode: 'data' },
  bot_ticket_set_status: { wire: 'bot_ticket_set_status', mode: 'data' },
  bot_player_clear_sessions: { wire: 'bot_player_clear_sessions', mode: 'data' },
  bot_kv_list: { wire: 'bot_kv_list', mode: 'data' },
  inspection_snapshot: { wire: 'inspection_snapshot', mode: 'data' },
  studio_project: { wire: 'studio_project', mode: 'data' },
  studio_surface_set: { wire: 'studio_surface_set', mode: 'data', nullable: ['baseHash'] },
  studio_project_set: {
    wire: 'studio_project_set',
    mode: 'data',
    nullable: ['brief', 'success', 'version', 'channels', 'limits', 'policy', 'plan', 'artifacts', 'checks', 'baseHash'],
  },
  platform_catalog: { wire: 'platform_catalog', mode: 'data' },
  knowledge_search: { wire: 'knowledge_search', mode: 'data' },
  evaluation_cases_read: { wire: 'evaluation_cases_read', mode: 'data' },
  evaluation_cases_save: {
    wire: 'evaluation_cases_save',
    mode: 'data',
    nullable: ['baseHash'],
  },
  evaluation_run: { wire: 'evaluation_run', mode: 'data', nullable: ['path'] },
  agent_run_ledger: { wire: 'agent_run_ledger', mode: 'data' },
  agent_tool_list: { wire: 'agent_tool_list', mode: 'data' },
  plugin_list: { wire: 'plugin_list', mode: 'data' },
  plugin_catalog: { wire: 'plugin_catalog', mode: 'data' },
  plugin_install: { wire: 'plugin_install', mode: 'data' },
  // Rust `uninstall` 成功回的是 `Response::ok()`（`data: null`），不是 `null` 数据。
  // 旧的 `callWire<null>` 会把成功当"没有返回数据"抛错；这里按真实的 void 语义登记。
  plugin_uninstall: { wire: 'plugin_uninstall', mode: 'void' },
  plugin_set_enabled: { wire: 'plugin_set_enabled', mode: 'data' },
  // 参数缺省要补 `{}`，不能按通用的 undefined → null 处理。
  plugin_invoke_tool: { wire: 'plugin_invoke_tool', mode: 'custom' },
  bot_process_model: { wire: 'bot_process_model', mode: 'data' },
  bot_process_mode_set: { wire: 'bot_process_mode_set', mode: 'data', nullable: ['baseHash'] },
  release_publish: { wire: 'release_publish', mode: 'data' },
  release_list: { wire: 'release_list', mode: 'data' },
  release_rollback: { wire: 'release_rollback', mode: 'data' },
  release_deploy: { wire: 'release_deploy', mode: 'data' },
  // 与 plugin_uninstall 同一类：handler 末尾走 `done()`，成功没有返回值。
  inspection_alert_set: {
    wire: 'inspection_alert_set',
    mode: 'void',
    nullable: ['silenceMinutes'],
  },
  inspection_settings_get: { wire: 'inspection_settings_get', mode: 'data' },
  inspection_settings_set: {
    wire: 'inspection_settings_set',
    mode: 'data',
    nullable: ['baseHash'],
  },
  settings_get: { wire: 'settings_get', mode: 'data' },
  metrics_summary: { wire: 'metrics_summary', mode: 'data' },
  metrics_timeline: { wire: 'metrics_timeline', mode: 'data' },
  settings_set: { wire: 'settings_set', mode: 'data' },
  'logs.tail': { wire: 'logs_tail', mode: 'data' },
  'agent.send': { wire: 'agent_send', mode: 'custom' },
  'agent.cancel': { wire: 'agent_cancel', mode: 'void' },
  'agent.approve': { wire: 'agent_approve', mode: 'void' },
  agent_sessions: { wire: 'agent_sessions', mode: 'data' },
  agent_session_load: { wire: 'agent_session_load', mode: 'data' },
  agent_session_delete: { wire: 'agent_session_delete', mode: 'void' },
  agent_sessions_page: {
    wire: 'agent_sessions_page',
    mode: 'data',
    nullable: ['cursor', 'limit'],
  },
  agent_sessions_prune: {
    wire: 'agent_sessions_prune',
    mode: 'data',
    nullable: ['maxCount', 'maxAgeDays', 'dryRun'],
  },
  'edit.apply': { wire: 'edit_apply', mode: 'void' },
  'edit.reject': { wire: 'edit_reject', mode: 'void' },
  'debug.set-breakpoints': { wire: 'debug_set_breakpoints', mode: 'void' },
  'debug.resume': { wire: 'debug_resume', mode: 'void' },
  'debug.step': { wire: 'debug_step', mode: 'void' },
  deviceStatus: { wire: 'device_status', mode: 'data' },
  deviceGrant: { wire: 'device_grant', mode: 'data' },
  deviceRevoke: { wire: 'device_revoke', mode: 'void' },
  deviceRequest: { wire: 'device_request', mode: 'void' },
  deviceSettingsGet: { wire: 'device_settings_get', mode: 'data' },
  deviceSettingsSet: { wire: 'device_settings_set', mode: 'data' },
  replay_run: { wire: 'replay_run', mode: 'data' },
  replaySaveFixture: { wire: 'replay_save_fixture', mode: 'data' },
  fixtureRun: { wire: 'fixture_run', mode: 'data' },
  'project.open': { wire: 'project_open', mode: 'custom' },
  // `template` 缺省时不能补 null：wire 上是可选字段，缺省才是标准脚手架。
  'project.create': { wire: 'project_create', mode: 'custom' },
  'project.connect_remote': { wire: 'project_connect_remote', mode: 'custom' },
  'dir.list': { wire: 'dir_list', mode: 'data' },
} satisfies { [K in CommandType]: CommandSpec<K> }

/** 需要 `ipc-tauri.ts` 专门适配的命令（其余全部走通用转发）。 */
export type CustomTauriCommandType = {
  [K in CommandType]: (typeof COMMAND_SPECS)[K]['mode'] extends 'custom' ? K : never
}[CommandType]

/** 当前 Web IDE 不消费的 wire 命令：加新命令时必须在这里显式决定。 */
export const UNUSED_WIRE_COMMANDS = [] as const satisfies readonly Exclude<
  WireCommand['type'],
  (typeof COMMAND_SPECS)[CommandType]['wire']
>[]

/** 生成物里的每条 wire 命令，要么有 UI 落点，要么在 `UNUSED_WIRE_COMMANDS` 里。 */
type MissingWireCommands = Exclude<
  Exclude<WireCommand['type'], (typeof COMMAND_SPECS)[CommandType]['wire']>,
  (typeof UNUSED_WIRE_COMMANDS)[number]
>

/**
 * 编译期闸门：`MissingWireCommands` 必须为空。
 *
 * 这是一个真实的 `true` 值，测试可直接断言；若生成物新增了未登记的 wire 命令，
 * 这里的类型会变成 `never`，赋值 `true` 当场报错。
 */
export const ALL_WIRE_COMMANDS_COVERED: [MissingWireCommands] extends [never] ? true : never = true

/** 走通用转发的命令（`custom` 的入参由本地适配定义，不参与 wire 入参对齐）。 */
type GenericCommandType = {
  [K in CommandType]: (typeof COMMAND_SPECS)[K]['mode'] extends 'custom' ? never : K
}[CommandType]

/** wire 命令的入参对象，去掉判别字段 `type`。 */
type WireArgs<W extends WireCommand['type']> = Omit<Extract<WireCommand, { type: W }>, 'type'>

/** registry 里登记的可选字段；只保留真正存在于该 wire 命令上的键。 */
type NullableKeys<K extends CommandType> = Extract<
  (typeof COMMAND_SPECS)[K] extends { nullable: readonly (infer F extends string)[] }
    ? F
    : never,
  keyof WireArgs<(typeof COMMAND_SPECS)[K]['wire']>
>

/**
 * 通用命令在 UI 侧的入参：wire 入参去掉 `type`，再把 `nullable` 字段变成可选。
 *
 * 这和 `ipc-tauri.ts` 的 `wireArgs` 是同一条规则：命令对象没给的字段，wire 上补
 * `null`；因此 UI 类型必须允许这些字段缺省，不能要求调用方先写一遍 `null`。
 */
type WireUiArgs<K extends GenericCommandType> = Omit<
  WireArgs<(typeof COMMAND_SPECS)[K]['wire']>,
  NullableKeys<K>
> &
  Partial<Pick<WireArgs<(typeof COMMAND_SPECS)[K]['wire']>, NullableKeys<K>>>

/**
 * 编译期闸门：每条通用命令的 `CommandInputs` 必须与生成物 `Command` 的入参**双向相等**。
 *
 * 单向 `UI extends Wire` 不够：wire 删掉一个字段时，UI 多出来的字段仍能通过结构检查。
 * 双向检查会把“Rust 改了 wire 字段、Web 手写类型没跟”变成编译错误。
 */
type CommandInputContract = {
  [K in GenericCommandType]: [CommandInputs[K]] extends [WireUiArgs<K>]
    ? [WireUiArgs<K>] extends [CommandInputs[K]]
      ? true
      : never
    : never
}

export const COMMAND_INPUTS_MATCH_WIRE: [CommandInputContract[keyof CommandInputContract]] extends [
  true,
]
  ? true
  : never = true

/** 成功形状是 `data: null` 的命令。 */
type VoidCommandType = {
  [K in CommandType]: (typeof COMMAND_SPECS)[K]['mode'] extends 'void' ? K : never
}[CommandType]

type NonVoidCommandType = Exclude<CommandType, VoidCommandType>

/**
 * 编译期闸门：`void` 命令的出参必须是 `null`，其余命令不能是 `null`。
 *
 * 这条和 `plugin_uninstall` / `inspection_alert_set` 的假失败同源：把 `Response::ok()`
 * 的成功形状登记错，运行时才会在真机上暴露。现在类型层先拦一次。
 */
type CommandOutputContract = {
  [K in VoidCommandType]: CommandOutputs[K] extends null ? true : never
} & {
  [K in NonVoidCommandType]: CommandOutputs[K] extends null ? never : true
}

export const COMMAND_OUTPUTS_MATCH_WIRE: [CommandOutputContract[keyof CommandOutputContract]] extends [
  true,
]
  ? true
  : never = true
