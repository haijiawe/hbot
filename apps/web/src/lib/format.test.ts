import { describe, expect, it } from 'vitest'
import { errorMessage, formatClock, formatCount, formatDayClock, logLevelLabel } from './format'

describe('formatClock', () => {
  it('0 与非有限值给空串（哨兵不是 1970 年零点）', () => {
    expect(formatClock(0)).toBe('')
    expect(formatClock(-1)).toBe('')
    expect(formatClock(Number.NaN)).toBe('')
    expect(formatClock(Number.POSITIVE_INFINITY)).toBe('')
  })

  it('给本地时分秒，两位补零', () => {
    const at = new Date(2026, 10, 21, 9, 5, 7).getTime()
    expect(formatClock(at)).toBe('09:05:07')
  })

  it('跨天只给钟点：作业看板与日志用的是同一种写法（原 job-board.clockOf 的用例）', () => {
    const at = new Date(2026, 0, 2, 23, 59, 59).getTime()
    expect(formatClock(at)).toBe('23:59:59')
  })
})

describe('formatCount', () => {
  it('按 zh-CN 千分位', () => {
    expect(formatCount(0)).toBe('0')
    expect(formatCount(1234567)).toBe('1,234,567')
  })
})

describe('formatDayClock', () => {
  it('0 与非有限值给空串（与会话活动「没有消息」同口径）', () => {
    expect(formatDayClock(0)).toBe('')
    expect(formatDayClock(-1)).toBe('')
    expect(formatDayClock(Number.NaN)).toBe('')
  })

  it('给本地月日与时分，跨天仍可辨', () => {
    const at = new Date(2026, 10, 23, 9, 5).getTime()
    expect(formatDayClock(at)).toBe('11-23 09:05')
    const late = new Date(2026, 11, 31, 23, 59).getTime()
    expect(formatDayClock(late)).toBe('12-31 23:59')
  })
})

describe('logLevelLabel', () => {
  it('四级都有大写标签（颜色之外必须有文字）', () => {
    expect(logLevelLabel('debug')).toBe('DEBUG')
    expect(logLevelLabel('info')).toBe('INFO')
    expect(logLevelLabel('warn')).toBe('WARN')
    expect(logLevelLabel('error')).toBe('ERROR')
  })
})

describe('errorMessage', () => {
  it('Error 取 message，其余转字符串', () => {
    expect(errorMessage(new Error('炸了'))).toBe('炸了')
    expect(errorMessage('炸了')).toBe('炸了')
    expect(errorMessage(null)).toBe('null')
  })
})
