import { describe, expect, it } from 'vitest'
import type { JobView } from '../generated'
import {
  BOARD_COLUMNS,
  groupJobs,
  inFlightCount,
  jobOutcome,
  jobStateLabel,
  waitOutcome,
  waitScopeLabel,
  waitStateLabel,
} from './job-board'

/** 一条作业的测试替身：只关心看板用到的字段，其余给稳定默认值。 */
function job(id: string, state: string, overrides: Partial<JobView> = {}): JobView {
  return {
    id: id as JobView['id'],
    name: 'tick',
    state,
    attempts: 1,
    budgetMs: 60_000,
    conversation: null,
    nextAt: 0,
    lastError: null,
    createdAt: 1_700_000_000_000,
    ...overrides,
  }
}

describe('groupJobs', () => {
  it('按三列分组且保持输入顺序', () => {
    const group = groupJobs([job('a', 'pending'), job('b', 'running'), job('c', 'done'), job('d', 'pending')])
    expect(group.queued.map((item) => item.id)).toEqual(['a', 'd'])
    expect(group.running.map((item) => item.id)).toEqual(['b'])
    expect(group.finished.map((item) => item.id)).toEqual(['c'])
  })

  it('三种终态都进已结束列', () => {
    const group = groupJobs([job('a', 'done'), job('b', 'failed'), job('c', 'cancelled')])
    expect(group.finished).toHaveLength(3)
    expect(group.queued).toHaveLength(0)
    expect(group.running).toHaveLength(0)
  })

  it('不认识的状态进已结束列，不丢行', () => {
    const group = groupJobs([job('a', 'quarantined')])
    expect(group.finished).toHaveLength(1)
    const total = BOARD_COLUMNS.reduce((sum, column) => sum + group[column.id].length, 0)
    expect(total).toBe(1)
  })

  it('空输入给三个空列', () => {
    const group = groupJobs([])
    expect(group).toEqual({ queued: [], running: [], finished: [] })
  })
})

describe('inFlightCount', () => {
  it('只数排队与运行中', () => {
    expect(inFlightCount([job('a', 'pending'), job('b', 'running'), job('c', 'done')])).toBe(2)
  })

  it('全结束是 0', () => {
    expect(inFlightCount([job('a', 'failed')])).toBe(0)
  })
})

describe('jobStateLabel', () => {
  it('认识的给中文', () => {
    expect(jobStateLabel('pending')).toBe('排队中')
    expect(jobStateLabel('running')).toBe('运行中')
    expect(jobStateLabel('done')).toBe('已完成')
    expect(jobStateLabel('failed')).toBe('失败')
    expect(jobStateLabel('cancelled')).toBe('已取消')
  })

  it('不认识的原样返回（不显示「未知」把线索藏起来）', () => {
    expect(jobStateLabel('quarantined')).toBe('quarantined')
  })
})

describe('waitStateLabel / waitScopeLabel', () => {
  it('等待状态给中文（与作业状态同一口径，不再打印英文原值）', () => {
    expect(waitStateLabel('pending')).toBe('等待中')
    expect(waitStateLabel('fulfilled')).toBe('已回应')
    expect(waitStateLabel('expired')).toBe('已超时')
    expect(waitStateLabel('cancelled')).toBe('已取消')
  })

  it('等待范围说清「谁能回答」，不写成与右边会话 ID 撞名的「会话」', () => {
    expect(waitScopeLabel('sender')).toBe('仅发送者')
    expect(waitScopeLabel('conversation')).toBe('会话中任何人')
  })

  it('不认识的原样返回（契约是开放字符串，不许显示「未知」把线索藏起来）', () => {
    expect(waitStateLabel('paused2')).toBe('paused2')
    expect(waitScopeLabel('everyone')).toBe('everyone')
  })
})

describe('jobOutcome', () => {
  it('只有 done 是 ok、failed 是 bad、其余 neutral', () => {
    expect(jobOutcome('done')).toBe('ok')
    expect(jobOutcome('failed')).toBe('bad')
    expect(jobOutcome('running')).toBe('neutral')
    expect(jobOutcome('quarantined')).toBe('neutral')
  })
})

describe('waitOutcome', () => {
  it('已回应是 ok、已超时是 bad、等待中与未知值保持 neutral', () => {
    expect(waitOutcome('fulfilled')).toBe('ok')
    expect(waitOutcome('expired')).toBe('bad')
    expect(waitOutcome('pending')).toBe('neutral')
    expect(waitOutcome('paused2')).toBe('neutral')
  })
})

// `formatClock` 的用例在 `lib/format.test.ts`（原来这里有一份 `clockOf` 的重复用例）。
