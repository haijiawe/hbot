/**
 * bot 启停判据的回归测试（`lib/bot-action.ts`）。
 *
 * 这些断言钉的是**用户按错按钮**那一类 bug：degraded 显示"启动"、过渡态还能再点一次、
 * 同一状态两处给相反动作。五个状态全覆盖，任何一个改了都会在这里红。
 */

import { describe, expect, it } from 'vitest'
import type { BotStatus } from './ipc'
import {
  BOT_STATUS_LABEL,
  canStart,
  canStop,
  isBusy,
  isRunning,
  primaryAction,
  statusDotClass,
} from './bot-action'

/** 契约里的五态（顺序稳定：stopped → starting → running → stopping → degraded）。 */
const STATES: readonly BotStatus[] = ['stopped', 'starting', 'running', 'stopping', 'degraded']

describe('BOT_STATUS_LABEL', function () {
  it('五态各有一个词，且不再有第二套说法', function () {
    expect(Object.keys(BOT_STATUS_LABEL).sort()).toEqual([...STATES].sort())
    expect(BOT_STATUS_LABEL.stopped).toBe('已停止')
    expect(BOT_STATUS_LABEL.starting).toBe('启动中')
    expect(BOT_STATUS_LABEL.running).toBe('运行中')
    expect(BOT_STATUS_LABEL.stopping).toBe('停止中')
    // 曾经的「降级运行」「bot 降级」都已收敛成这一个词。
    expect(BOT_STATUS_LABEL.degraded).toBe('降级')
    for (const status of STATES) {
      expect(BOT_STATUS_LABEL[status].length).toBeGreaterThan(0)
    }
  })
})

describe('isRunning：degraded 也算在跑', function () {
  it('running / degraded 为真', function () {
    expect(isRunning('running')).toBe(true)
    expect(isRunning('degraded')).toBe(true)
  })

  it('其余三态为假', function () {
    expect(isRunning('stopped')).toBe(false)
    expect(isRunning('starting')).toBe(false)
    expect(isRunning('stopping')).toBe(false)
  })
})

describe('isBusy：过渡态', function () {
  it('starting / stopping 为真', function () {
    expect(isBusy('starting')).toBe(true)
    expect(isBusy('stopping')).toBe(true)
  })

  it('落定态为假（stopped / running / degraded）', function () {
    expect(isBusy('stopped')).toBe(false)
    expect(isBusy('running')).toBe(false)
    expect(isBusy('degraded')).toBe(false)
  })
})

describe('canStart / canStop', function () {
  it('只有 stopped 能启动', function () {
    for (const status of STATES) {
      expect(canStart(status), status).toBe(status === 'stopped')
    }
  })

  it('只有 running / degraded 能停止', function () {
    for (const status of STATES) {
      expect(canStop(status), status).toBe(status === 'running' || status === 'degraded')
    }
  })

  it('两条命令永远互斥：同一状态不可能既能启动又能停止', function () {
    for (const status of STATES) {
      expect(canStart(status) && canStop(status), status).toBe(false)
    }
  })
})

describe('primaryAction：一个状态一个主动作', function () {
  const expected: Record<BotStatus, { kind: 'start' | 'stop'; label: '启动' | '停止'; disabled: boolean }> = {
    stopped: { kind: 'start', label: '启动', disabled: false },
    starting: { kind: 'start', label: '启动', disabled: true },
    running: { kind: 'stop', label: '停止', disabled: false },
    stopping: { kind: 'stop', label: '停止', disabled: true },
    degraded: { kind: 'stop', label: '停止', disabled: false },
  }

  it('五态的动作、动词、禁用状态唯一确定', function () {
    for (const status of STATES) {
      expect(primaryAction(status), status).toEqual(expected[status])
    }
  })

  it('degraded 的主动作是停止（这是以前首页与状态栏互相矛盾的根因）', function () {
    const action = primaryAction('degraded')
    expect(action.kind).toBe('stop')
    expect(action.label).toBe('停止')
    expect(action.disabled).toBe(false)
  })

  it('过渡态两个入口都禁用，不允许再发一条命令', function () {
    expect(primaryAction('starting').disabled).toBe(true)
    expect(primaryAction('stopping').disabled).toBe(true)
  })

  it('非过渡态一定可点，且动作与 canStart / canStop 一致', function () {
    for (const status of STATES) {
      const action = primaryAction(status)
      expect(action.disabled, status).toBe(isBusy(status))
      if (isBusy(status)) continue
      if (action.kind === 'start') {
        expect(canStart(status), status).toBe(true)
        expect(canStop(status), status).toBe(false)
      } else {
        expect(canStop(status), status).toBe(true)
        expect(canStart(status), status).toBe(false)
      }
    }
  })
})

describe('statusDotClass', function () {
  it('五态各有一个类名，形状固定为 status-dot status-dot--<状态>', function () {
    const seen = new Set<string>()
    for (const status of STATES) {
      const className = statusDotClass(status)
      expect(className).toBe('status-dot status-dot--' + status)
      seen.add(className)
    }
    // 五态不能共用同一个类名：颜色/形状是给用户看的第二信号。
    expect(seen.size).toBe(STATES.length)
  })
})
