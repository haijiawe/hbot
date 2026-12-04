// @vitest-environment jsdom
/**
 * 巡检告警处置：确认 / 静默 / 恢复都走 `inspection_alert_set`，成功后重读快照。
 *
 * 这里用 mock 的 `hub-api` 精确控制快照，不依赖 demo 数据里必须有一条 error。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { getInspectionSnapshot, setInspectionSettings } from '../../lib/hub-api'
import { useRunStore } from '../../stores/run-store'
import { HubInspection } from './hub-inspection'

const state = vi.hoisted(() => ({
  phase: 'open' as 'open' | 'acknowledged' | 'silenced',
  acknowledgedAt: null as number | null,
  silencedUntil: null as number | null,
}))

vi.mock('../../lib/hub-api', () => ({
  getInspectionSnapshot: vi.fn(async () => ({
    generatedAt: 1_700_000_000_000,
    window: 200,
    bots: [
      {
        botId: 'bot-1',
        name: '演示 bot',
        platform: 'local',
        status: 'stopped',
        uptimeSec: null,
        queueDepth: null,
        consecutiveFailures: 2,
        degraded: true,
        restoredOutbound: null,
        recentErrors: 3,
        recentWarnings: 1,
        recentLogs: 40,
        lastLogAt: 1_700_000_000_000,
        lastErrorAt: 1_699_999_999_000,
        alertPhase: state.phase,
        acknowledgedAt: state.acknowledgedAt,
        silencedUntil: state.silencedUntil,
        errorThresholdHit: true,
        warningThresholdHit: false,
        lastActivityAgeSec: 0,
        stale: false,
        recoveryAttempts: 0,
        recoveryExhausted: false,
        lastRecoveryAt: null,
        nextRecoveryAt: null,
      },
    ],
    running: 0,
    degraded: 1,
    failing: 1,
    settings: {
      errorThreshold: 1,
      warningThreshold: 5,
      maxLastActivityAgeSec: null,
      notify: true,
      autoRecovery: {
        enabled: false,
        maxAttempts: 3,
        cooldownSec: 60,
        requireNoActiveTurn: true,
      },
      perBotDisabled: [],
      hash: 'mock-hash',
    },
    recoveries: [],
    notifications: [],
  })),
  setInspectionSettings: vi.fn(async () => ({
    errorThreshold: 1,
    warningThreshold: 5,
    maxLastActivityAgeSec: null,
    notify: true,
    autoRecovery: {
      enabled: false,
      maxAttempts: 3,
      cooldownSec: 60,
      requireNoActiveTurn: true,
    },
    perBotDisabled: [],
    hash: 'mock-hash',
  })),
  setInspectionAlert: vi.fn(async (_botId: string, action: 'ack' | 'silence' | 'clear', minutes: number | null) => {
    if (action === 'ack') {
      state.phase = 'acknowledged'
      state.acknowledgedAt = 1_700_000_000_000
      state.silencedUntil = null
    } else if (action === 'silence') {
      state.phase = 'silenced'
      state.silencedUntil = 1_700_000_000_000 + (minutes ?? 0) * 60_000
    } else {
      state.phase = 'open'
      state.acknowledgedAt = null
      state.silencedUntil = null
    }
    return null
  }),
}))

afterEach(() => {
  cleanup()
  state.phase = 'open'
  state.acknowledgedAt = null
  state.silencedUntil = null
  useRunStore.setState({ inspectionNotice: null })
})

describe('HubInspection 告警处置', () => {
  it('确认后显示已确认，恢复后回到未处置；静默显示截止时间', async () => {
    render(<HubInspection onNavigate={() => undefined} />)

    expect(await screen.findByRole('heading', { name: '先看：演示 bot' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '定位这台' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '启动' })).toBeTruthy()
    expect(screen.getAllByText('未处置')).toHaveLength(2)
    fireEvent.click(screen.getByRole('button', { name: '确认' }))
    await waitFor(() => expect(screen.getAllByText('未处置')).toHaveLength(1))
    expect(screen.getByText(/已确认/)).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: '恢复告警' }))
    await waitFor(() => expect(screen.getAllByText('未处置')).toHaveLength(2))

    fireEvent.click(screen.getByRole('button', { name: '静默 1h' }))
    await waitFor(() => expect(screen.getByText(/静默至/)).toBeTruthy())
  })

  it('保存自动恢复设置时带上旧 hash，不回写前端猜测的状态', async () => {
    render(<HubInspection onNavigate={() => undefined} />)

    const settingsButton = await screen.findByRole('button', { name: /阈值与自动恢复/ })
    expect(settingsButton.getAttribute('aria-expanded')).toBe('false')
    fireEvent.click(settingsButton)

    const toggle = await screen.findByRole('checkbox', { name: '自动恢复' })
    fireEvent.click(toggle)
    fireEvent.click(screen.getByRole('button', { name: '保存巡检设置' }))

    await waitFor(() =>
      expect(vi.mocked(setInspectionSettings)).toHaveBeenCalledWith(
        expect.objectContaining({
          autoRecovery: expect.objectContaining({ enabled: true }),
        }),
        'mock-hash',
      ),
    )
  })

  it('消费最近通知事件，并渲染独立的通知投递记录', async () => {
    const base = await getInspectionSnapshot()
    vi.mocked(getInspectionSnapshot).mockResolvedValueOnce({
      ...base,
      notifications: [
        {
          botId: 'bot-1',
          name: '演示 bot',
          recoveryId: 'recovery-1',
          attemptedAt: 1_700_000_000_000,
          attempt: 2,
          outcome: 'started',
          channel: 'in_app',
          state: 'delivered',
          error: null,
        },
      ],
    })
    useRunStore.setState({
      inspectionNotice: {
        id: 1,
        botId: 'bot-1',
        botName: '演示 bot',
        attempt: 2,
        outcome: 'started',
        error: null,
        at: 1_700_000_000_000,
      },
    })

    render(<HubInspection onNavigate={() => undefined} />)

    expect(await screen.findByText(/最近一条巡检通知/)).toBeTruthy()
    expect(await screen.findByRole('heading', { name: '通知投递记录' })).toBeTruthy()
    expect(screen.getByText('已推送')).toBeTruthy()
    expect(screen.getByText('站内')).toBeTruthy()
  })
})
