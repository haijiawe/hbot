/**
 * 巡检恢复任务：把“已发起重启/重连”升级为可跟踪的恢复闭环。
 *
 * - 任务状态固定为 queued → running → succeeded / failed / timeout；
 * - 重启实例以进程在线 + 当前 PID 探活通过为准；重连适配器还必须 connected；
 * - 失败不会伪造告警已恢复，恢复任务与实时告警各自独立；
 * - 任务落盘，supervisor 重启后仍可查询；保留最近的已完成任务。
 */
import { randomBytes } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs'
import { dirname } from 'node:path'

export const RECOVERY_STATES = ['queued', 'running', 'succeeded', 'failed', 'timeout']
export const ACTIVE_RECOVERY_STATES = new Set(['queued', 'running'])
const MAX_TASKS = 80
const MAX_CHECKS = 12
const DEFAULT_TIMEOUT_MS = 30_000
const ACTIONS = new Set(['bot', 'adapter'])

const iso = (ms) => new Date(ms).toISOString()
const time = (value) => {
  const parsed = Date.parse(String(value || ''))
  return Number.isFinite(parsed) ? parsed : 0
}
const stateIsActive = (state) => ACTIVE_RECOVERY_STATES.has(state)
const clampText = (value, max = 240) => String(value || '').trim().slice(0, max)

const normalizePid = (value) => {
  const pid = Number(value)
  return Number.isInteger(pid) && pid > 0 ? pid : null
}

const normalizeCheck = (raw) => {
  if (!raw || typeof raw !== 'object') return null
  return {
    at: typeof raw.at === 'string' ? raw.at : '',
    ok: raw.ok === true,
    processAlive: raw.processAlive === true,
    probeOk: raw.probeOk === true,
    adapterState: clampText(raw.adapterState, 48) || 'unknown',
    reason: clampText(raw.reason, 160),
  }
}

export function normalizeRecoveryTask(raw, now = Date.now()) {
  if (!raw || typeof raw !== 'object') return null
  const action = ACTIONS.has(raw.action) ? raw.action : ''
  const botId = clampText(raw.botId, 64)
  if (!action || !botId) return null
  const state = RECOVERY_STATES.includes(raw.state) ? raw.state : 'queued'
  return {
    id: clampText(raw.id, 120) || `rec_${botId}_${action}_${now}`,
    action,
    botId,
    botName: clampText(raw.botName, 120),
    platform: clampText(raw.platform, 32),
    source: clampText(raw.source, 32) || 'manual',
    state,
    createdAt: typeof raw.createdAt === 'string' ? raw.createdAt : iso(now),
    startedAt: typeof raw.startedAt === 'string' ? raw.startedAt : null,
    completedAt: typeof raw.completedAt === 'string' ? raw.completedAt : null,
    deadlineAt: typeof raw.deadlineAt === 'string' ? raw.deadlineAt : null,
    oldPid: normalizePid(raw.oldPid),
    newPid: normalizePid(raw.newPid),
    attempts: Number.isInteger(raw.attempts) && raw.attempts >= 0 ? raw.attempts : 0,
    lastCheckAt: typeof raw.lastCheckAt === 'string' ? raw.lastCheckAt : null,
    lastError: clampText(raw.lastError, 240),
    reason: clampText(raw.reason, 240),
    checks: Array.isArray(raw.checks) ? raw.checks.map(normalizeCheck).filter(Boolean).slice(-MAX_CHECKS) : [],
  }
}

const emptyState = () => ({ version: 1, updatedAt: null, tasks: {} })

function loadState(file) {
  const state = emptyState()
  if (!file || !existsSync(file)) return { state, loadError: '' }
  try {
    const parsed = JSON.parse(readFileSync(file, 'utf8'))
    state.updatedAt = typeof parsed?.updatedAt === 'string' ? parsed.updatedAt : null
    const tasks = parsed?.tasks && typeof parsed.tasks === 'object' ? parsed.tasks : {}
    for (const [id, raw] of Object.entries(tasks)) {
      const task = normalizeRecoveryTask({ ...raw, id }, time(raw?.createdAt) || Date.now())
      if (task) state.tasks[id] = task
    }
    return { state, loadError: '' }
  } catch (err) {
    return { state, loadError: err.message }
  }
}

/**
 * 只根据真实健康信息判断是否成功。失败时返回 running，由调用方按 deadline 收敛为 timeout；
 * 这样不会因为一次探活抖动就把任务误判为最终失败。
 */
export function evaluateRecoveryHealth(task, health = {}, now = Date.now()) {
  if (!task || !stateIsActive(task.state)) {
    return { ok: task?.state === 'succeeded', state: task?.state || 'failed', reason: task?.reason || '' }
  }
  const deadline = time(task.deadlineAt)
  if (deadline && now >= deadline) {
    return {
      ok: false,
      state: 'timeout',
      reason: `30 秒内未达到健康条件${task.lastError ? `：${task.lastError}` : ''}`,
    }
  }

  const processAlive = health.processAlive === true
  const processStatus = clampText(health.processStatus, 32) || 'unknown'
  const probeOk = health.probeOk === true
  const adapterState = clampText(health.adapterState, 48) || 'unknown'
  const reasons = []
  if (!processAlive) reasons.push('进程未在线')
  else if (['offline', 'stopping', 'stopped'].includes(processStatus)) reasons.push(`进程状态 ${processStatus}`)
  if (!probeOk) reasons.push('当前 PID 探活未通过')
  // 重启实例只对实例进程与探活负责；适配器状态由独立的 adapter 恢复任务/告警跟踪。
  // 重连适配器则必须真的 connected，不能用“进程还活着”替代。
  if (task.action === 'adapter' && adapterState !== 'connected') reasons.push(`适配器 ${adapterState}`)

  if (!reasons.length) {
    return {
      ok: true,
      state: 'succeeded',
      reason:
        task.action === 'adapter'
          ? '进程在线、当前 PID 探活通过、适配器已连接'
          : `进程在线、当前 PID 探活通过${adapterState === 'connected' ? '、适配器已连接' : `；适配器 ${adapterState} 由独立告警跟踪`}`,
    }
  }
  return { ok: false, state: 'running', reason: reasons.join('；') }
}

export class InspectionRecoveryStore {
  constructor(file, options = {}) {
    this.file = file
    this.timeoutMs = Number.isInteger(options.timeoutMs) && options.timeoutMs >= 10_000
      ? options.timeoutMs
      : DEFAULT_TIMEOUT_MS
    const loaded = loadState(file)
    this.state = loaded.state
    this.loadError = loaded.loadError
    this.persistError = ''
    this.prune()
  }

  persist() {
    if (!this.file) return
    try {
      mkdirSync(dirname(this.file), { recursive: true })
      const tmp = `${this.file}.${process.pid}.tmp`
      writeFileSync(tmp, `${JSON.stringify(this.state, null, 2)}\n`, { mode: 0o600 })
      renameSync(tmp, this.file)
      this.persistError = ''
    } catch (err) {
      this.persistError = err.message
    }
  }

  prune() {
    const tasks = Object.values(this.state.tasks)
    if (tasks.length <= MAX_TASKS) return false
    const active = tasks.filter((task) => stateIsActive(task.state))
    const finished = tasks
      .filter((task) => !stateIsActive(task.state))
      .sort((a, b) => time(a.completedAt || a.createdAt) - time(b.completedAt || b.createdAt))
    const keep = [...active, ...finished.slice(-Math.max(0, MAX_TASKS - active.length))]
    this.state.tasks = Object.fromEntries(keep.map((task) => [task.id, task]))
    return true
  }

  activeFor(botId, action) {
    return Object.values(this.state.tasks).find(
      (task) => task.botId === botId && task.action === action && stateIsActive(task.state),
    ) || null
  }

  latestFor(botId, action) {
    return Object.values(this.state.tasks)
      .filter((task) => task.botId === botId && task.action === action)
      .sort((a, b) => time(b.createdAt) - time(a.createdAt))[0] || null
  }

  get(id) {
    return this.state.tasks[id] || null
  }

  create({ action, botId, botName = '', platform = '', source = 'manual', now = Date.now() }) {
    if (!ACTIONS.has(action)) return { ok: false, error: '恢复动作只能是 bot 或 adapter' }
    const id = clampText(botId, 64)
    if (!id) return { ok: false, error: '缺少目标实例' }
    const active = this.activeFor(id, action)
    if (active) {
      return { ok: false, code: 'recovery_in_progress', error: '该目标已有恢复任务进行中', task: active }
    }
    const task = {
      id: `rec_${randomBytes(5).toString('hex')}`,
      action,
      botId: id,
      botName: clampText(botName, 120),
      platform: clampText(platform, 32),
      source: clampText(source, 32) || 'manual',
      state: 'queued',
      createdAt: iso(now),
      startedAt: null,
      completedAt: null,
      deadlineAt: iso(now + this.timeoutMs),
      oldPid: null,
      newPid: null,
      attempts: 0,
      lastCheckAt: null,
      lastError: '',
      reason: '',
      checks: [],
    }
    this.state.tasks[task.id] = task
    this.state.updatedAt = iso(now)
    this.prune()
    this.persist()
    return { ok: true, task }
  }

  markRunning(id, { oldPid = null, newPid = null, now = Date.now(), note = '' } = {}) {
    const task = this.state.tasks[id]
    if (!task || !stateIsActive(task.state)) return null
    task.state = 'running'
    task.startedAt = iso(now)
    task.deadlineAt = iso(now + this.timeoutMs)
    task.oldPid = normalizePid(oldPid)
    task.newPid = normalizePid(newPid)
    task.lastError = ''
    task.reason = clampText(note, 240)
    this.state.updatedAt = iso(now)
    this.persist()
    return task
  }

  finish(id, state, reason = '', now = Date.now()) {
    const task = this.state.tasks[id]
    if (!task) return null
    if (!RECOVERY_STATES.includes(state) || stateIsActive(state)) return task
    task.state = state
    task.completedAt = iso(now)
    task.reason = clampText(reason, 240)
    task.lastError = state === 'succeeded' ? '' : task.reason
    this.state.updatedAt = iso(now)
    this.persist()
    return task
  }

  /**
   * 对 active 任务做一轮健康检查。返回本轮刚进入最终状态的任务，供调用方推送恢复结果通知。
   */
  checkActive(healthFor, now = Date.now()) {
    const checked = []
    const completed = []
    let changed = false
    for (const task of Object.values(this.state.tasks)) {
      if (!stateIsActive(task.state)) continue
      const deadline = time(task.deadlineAt)
      if (task.state === 'queued') {
        if (deadline && now >= deadline) {
          this.finish(task.id, 'timeout', '恢复任务排队超时', now)
          checked.push(task)
          completed.push(task)
          changed = true
        }
        continue
      }
      if (deadline && now >= deadline) {
        this.finish(task.id, 'timeout', `30 秒内未达到健康条件${task.lastError ? `：${task.lastError}` : ''}`, now)
        checked.push(task)
        completed.push(task)
        changed = true
        continue
      }
      let health = {}
      try {
        health = healthFor(task) || {}
      } catch (err) {
        health = { processAlive: false, probeOk: false, adapterState: 'unknown', reason: err.message }
      }
      const verdict = evaluateRecoveryHealth(task, health, now)
      task.attempts += 1
      task.lastCheckAt = iso(now)
      task.lastError = verdict.ok ? '' : clampText(verdict.reason, 200)
      const check = {
        at: iso(now),
        ok: verdict.ok,
        processAlive: health.processAlive === true,
        probeOk: health.probeOk === true,
        adapterState: clampText(health.adapterState, 48) || 'unknown',
        reason: clampText(health.reason || verdict.reason, 160),
      }
      task.checks.push(check)
      if (task.checks.length > MAX_CHECKS) task.checks.shift()
      checked.push(task)
      changed = true

      if (verdict.state === 'succeeded') {
        this.finish(task.id, 'succeeded', verdict.reason, now)
        completed.push(task)
      } else if (verdict.state === 'timeout') {
        this.finish(task.id, 'timeout', verdict.reason, now)
        completed.push(task)
      }
    }
    if (changed) {
      this.state.updatedAt = iso(now)
      this.prune()
      this.persist()
    }
    return { checked, completed }
  }

  summary() {
    const tasks = Object.values(this.state.tasks)
    return {
      active: tasks.filter((task) => stateIsActive(task.state)).length,
      succeeded: tasks.filter((task) => task.state === 'succeeded').length,
      failed: tasks.filter((task) => task.state === 'failed').length,
      timeout: tasks.filter((task) => task.state === 'timeout').length,
      total: tasks.length,
      updatedAt: this.state.updatedAt,
    }
  }

  public(limit = 12) {
    const max = Math.max(1, Math.min(80, Number(limit) || 12))
    const tasks = Object.values(this.state.tasks)
      .sort((a, b) => {
        const activeDelta = Number(stateIsActive(b.state)) - Number(stateIsActive(a.state))
        if (activeDelta) return activeDelta
        return time(b.createdAt) - time(a.createdAt)
      })
      .slice(0, max)
      .map((task) => ({ ...task, checks: task.checks.slice(-MAX_CHECKS) }))
    return { tasks, summary: this.summary() }
  }
}

export function createInspectionRecoveryStore(file, options = {}) {
  return new InspectionRecoveryStore(file, options)
}
