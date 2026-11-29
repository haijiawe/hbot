// @vitest-environment jsdom
/**
 * 启动台图表：平台分布只数 `bot_list.platform`，消息曲线只画真实桶；
 * 空数据与读取失败都必须说清楚，不能画成 0。
 */

import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { BotSummary } from '../../lib/ipc'
import { getMetricsTimeline } from '../../lib/hub-api'
import { OverviewCharts } from './overview-charts'

vi.mock('../../lib/hub-api', () => ({ getMetricsTimeline: vi.fn() }))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

function bot(botId: string, platform: string): BotSummary {
  return { botId, name: botId, platform, status: 'stopped', updatedAt: 0 }
}

describe('OverviewCharts', () => {
  it('平台分布按 bot_list.platform 真实计数', () => {
    vi.mocked(getMetricsTimeline).mockResolvedValue({
      generatedAt: 0,
      since: 0,
      bucketMs: 60 * 60 * 1000,
      points: [],
    })
    render(<OverviewCharts bots={[bot('a', 'local'), bot('b', 'local'), bot('c', 'onebot11')]} />)

    expect(screen.getByText('2')).toBeTruthy()
    expect(screen.getByText('1')).toBeTruthy()
    expect(screen.getByText('本地')).toBeTruthy()
  })

  it('没有消息桶时不画 0 线', async () => {
    vi.mocked(getMetricsTimeline).mockResolvedValue({
      generatedAt: 0,
      since: 0,
      bucketMs: 60 * 60 * 1000,
      points: [],
    })
    render(<OverviewCharts bots={[]} />)
    expect(await screen.findByText('这个窗口没有消息记录：不画 0 线。')).toBeTruthy()
  })

  it('读取失败原样显示错误，不伪装成空数据', async () => {
    vi.mocked(getMetricsTimeline).mockRejectedValue(new Error('数据库忙'))
    render(<OverviewCharts bots={[]} />)
    expect(await screen.findByText(/消息曲线读取失败：数据库忙/)).toBeTruthy()
  })
})
