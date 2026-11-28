/**
 * 作业/等待快照的**共享缓存**（首页与作业看板共用一份）。
 *
 * 为什么不是每个组件各自 `useEffect` + `setInterval`：
 * ① 同一份数据被两面同时挂载时（首页第三段 + 看板）会各发一轮请求，
 *    两个定时器相位不同，同一秒里打两次 `bot_jobs`；
 * ② 状态一变就要重读，而每个组件都得自己盯 `status`，容易漏一处；
 * ③ 首屏切走再切回来会从 0 重读，那几十毫秒里数字显示成「—」。
 *
 * 这里只有一份状态：订阅者计数 > 0 才开表，最后一个订阅者走掉就停表；
 * `invalidate()` 让状态变化立刻重读（不等下一拍）。定时器是**唯一**的轮询源。
 *
 * 不引 TanStack Query：这个仓库没有那个依赖，4 个数字不值得为它背一整套缓存库
 * （见 docs/pitfalls.md 160）。
 */

import { useCallback, useSyncExternalStore } from 'react'
import type { JobView, TicketView, WaitView } from '../generated'
import { errorMessage } from './format'
import { dispatch } from './ipc'

/** 一次取多少作业/等待：首页只要 4 个数字，看板另有自己的分页查询。 */
const JOB_LIMIT = 60
const WAIT_LIMIT = 64
/** 工单与作业同一拍读取；客服面板只显示最近若干条。 */
const TICKET_LIMIT = 60
/** 重读间隔：跟得上人的节奏，又不至于把 `bot_jobs` 打成热路径。 */
const POLL_MS = 5_000

export interface JobSnapshot {
  /** 这份快照属于哪个 bot：与当前订阅的不一致时界面显示「—」，不拿 0 冒充。 */
  botId: string
  jobs: JobView[]
  waits: WaitView[]
  /** 客服工单（`bot_kv` 的 `ticket:` 前缀，新的在前）。 */
  tickets: TicketView[]
  /** 上一次读取失败的原因（保留上一批数字，只在旁边挂一行）。 */
  error: string | null
  /** 是否已经成功读到过这一台 bot 的快照。 */
  loaded: boolean
}

function emptySnapshot(botId: string): JobSnapshot {
  return { botId, jobs: [], waits: [], tickets: [], error: null, loaded: false }
}

let current: JobSnapshot = emptySnapshot('')
let subscribedBotId = ''
const listeners = new Set<() => void>()
let timer: number | null = null
let inFlight = false
/** 读的过程中又被要求重读：等这一轮回来立刻再跑一次，不并发。 */
let again = false

function emit(): void {
  for (const listener of listeners) listener()
}

async function reload(): Promise<void> {
  const botId = subscribedBotId
  if (botId.length === 0) return
  // 上一次还没回来就记账、不并发：请求会越堆越多，而且先发后到会把新数字盖成旧数字。
  if (inFlight) {
    again = true
    return
  }
  inFlight = true
  try {
    const [jobs, waits, tickets] = await Promise.all([
      dispatch({ type: 'bot_jobs', botId, limit: JOB_LIMIT }),
      dispatch({ type: 'bot_waits', botId, limit: WAIT_LIMIT }),
      dispatch({ type: 'bot_tickets', botId, limit: TICKET_LIMIT }),
    ])
    // 读盘期间换了 bot：这批数字属于上一台，落地就会把别人的摆到这一台下面。
    if (subscribedBotId !== botId) return
    current = { botId, jobs, waits, tickets, error: null, loaded: true }
    emit()
  } catch (cause) {
    if (subscribedBotId !== botId) return
    // 失败保留上一批数字（还是刚才那份真实快照），只挂一行错。
    current = { ...current, botId, error: `读取作业快照失败：` + errorMessage(cause) }
    emit()
  } finally {
    inFlight = false
    if (again) {
      again = false
      void reload()
    }
  }
}

function startTimer(): void {
  stopTimer()
  timer = window.setInterval(() => void reload(), POLL_MS)
}

function stopTimer(): void {
  if (timer === null) return
  window.clearInterval(timer)
  timer = null
}

/**
 * 订阅某一台 bot 的快照。返回退订函数（最后一个订阅者走掉就停表）。
 *
 * 换 bot 时立刻清空并重读：留旧数字比留空更糟 —— 用户会以为 B 也有 A 的作业。
 */
export function subscribeJobSnapshot(botId: string, listener: () => void): () => void {
  const switched = botId !== subscribedBotId
  if (switched) {
    subscribedBotId = botId
    current = emptySnapshot(botId)
    again = false
    emit()
  }
  listeners.add(listener)
  // 只有第一个订阅者（或换了 bot）才立刻读：后来者复用这一拍，
  // 否则 N 个组件同时挂载会各自触发一轮，等于没去掉重复。
  if (listeners.size === 1) startTimer()
  if (switched || listeners.size === 1) void reload()
  return () => {
    listeners.delete(listener)
    if (listeners.size === 0) {
      stopTimer()
      // 退订不清数字：切回首页时先显示旧快照，下一拍再对齐，避免闪一下「—」。
    }
  }
}

/** 当前快照（未订阅时是上一台 bot 的最后一份，`botId` 用来判断是否属于当前这一台）。 */
export function getJobSnapshot(): JobSnapshot {
  return current
}

/** 状态一变就立刻重读（`runStore` 在 `bot.status` 事件与启停后调用）。 */
export function invalidateJobSnapshot(): void {
  if (listeners.size === 0) return
  void reload()
}

/** 测试用：把模块级状态清干净（真实运行里不需要，进程退出即结束）。 */
export function resetJobSnapshotForTests(): void {
  stopTimer()
  listeners.clear()
  subscribedBotId = ''
  current = emptySnapshot('')
  inFlight = false
  again = false
}

/** `botId` 为空时返回一份空快照，`loaded` 恒为 false（界面显示「—」而不是 0）。 */
export function useJobSnapshot(botId: string): JobSnapshot {
  const subscribe = useCallback(
    (listener: () => void) =>
      botId.length === 0 ? () => {} : subscribeJobSnapshot(botId, listener),
    [botId],
  )
  return useSyncExternalStore(subscribe, getJobSnapshot)
}
