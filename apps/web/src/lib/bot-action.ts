/**
 * bot 启停的**唯一判据**：状态 → 能不能点、点了做什么、显示什么词。
 *
 * 为什么必须收成一个纯函数：此前同一个状态在首页大按钮、状态栏药丸、底部 RunControls
 * 三处各判一次，互相矛盾（degraded 时首页说"启动"、状态栏说"停止"；starting 时一处可点、
 * 一处禁用）。用户按了相反的动作，核心回 `-32003 已在运行` —— 界面的错，用户买单。
 * 所以四件事只在这里定义一次，组件只消费、不再自己拼条件（坑 148/149）：
 *
 * 1. `isRunning`：在跑。**degraded 也算在跑** —— 它是"跑着但不健康"，进程还占着，
 *    用户要能停掉它；把它当"没跑"会让首页在降级时报"启动"，而核心拒绝。
 * 2. `isBusy`：过渡态。命令已发出、状态未落定，两个入口都必须禁用；
 *    此时再点一次会让 start/stop 两条命令互相打架，最终状态取决于哪条先到。
 * 3. `canStart` / `canStop`：两条命令各自的前置条件，互斥且唯一。
 * 4. `primaryAction`：那一个主按钮到底做什么 —— 标签、命令种类、是否禁用。
 *
 * 只依赖契约里的 `BotStatus` 五态，不读 store、不碰 DOM，测试直接喂状态。
 */

import type { BotStatus } from './ipc'

/**
 * 用户看到的状态词（**唯一一份**）。
 *
 * 状态栏在前面加「bot 」前缀（"bot 已停止"），首页与列表直接用它。
 * 不再有第二张表（曾经同时存在「降级」「降级运行」「bot 降级」三种说法）。
 */
export const BOT_STATUS_LABEL: Readonly<Record<BotStatus, string>> = {
  stopped: '已停止',
  starting: '启动中',
  running: '运行中',
  stopping: '停止中',
  degraded: '降级',
}

/** 在跑：运行中或降级运行。degraded 仍然占着进程，必须能被停掉。 */
export function isRunning(status: BotStatus): boolean {
  return status === 'running' || status === 'degraded'
}

/** 过渡态：命令已发出、状态还没落定。此期间所有启停入口一律禁用。 */
export function isBusy(status: BotStatus): boolean {
  return status === 'starting' || status === 'stopping'
}

/** 能不能发 `bot.start`：只有彻底停了才能启动。 */
export function canStart(status: BotStatus): boolean {
  return status === 'stopped'
}

/** 能不能发 `bot.stop`：在跑（含 degraded）才能停。 */
export function canStop(status: BotStatus): boolean {
  return isRunning(status)
}

/** 主动作的描述：点下去发哪条命令、按钮上写什么、能不能点。 */
export interface PrimaryAction {
  /** 点下去要发的命令（禁用时表示"本来要发的那条"）。 */
  kind: 'start' | 'stop'
  /** 动词（首页拼成「启动 bot」/「停止 bot」，状态栏用作后缀）。 */
  label: '启动' | '停止'
  /** 过渡态禁用；其余状态可点。 */
  disabled: boolean
}

/**
 * 同一状态只对应一个主动作。
 *
 * - `stopped` → 启动（可点）
 * - `running` / `degraded` → 停止（可点）；degraded 主动作是停止，不是启动
 * - `starting` / `stopping` → 沿用"已发出的那条命令"，但禁用
 */
export function primaryAction(status: BotStatus): PrimaryAction {
  if (status === 'starting') return { kind: 'start', label: '启动', disabled: true }
  if (status === 'stopping') return { kind: 'stop', label: '停止', disabled: true }
  if (canStop(status)) return { kind: 'stop', label: '停止', disabled: false }
  return { kind: 'start', label: '启动', disabled: false }
}

/**
 * 状态点的类名：颜色不是唯一信号，五态各有形状/色调（见 app.css）。
 * 类名形状固定为 `status-dot status-dot--<状态>`，与样式表同一套词。
 */
export function statusDotClass(status: BotStatus): string {
  return 'status-dot status-dot--' + status
}
