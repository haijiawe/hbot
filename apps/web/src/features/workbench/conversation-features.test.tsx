// @vitest-environment jsdom
/**
 * 会话覆盖：默认值不是覆盖；恢复默认要真的下发删除，改为覆盖要真的建覆盖。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { FeatureView } from '../../lib/ipc'
import { ConversationFeatures } from './conversation-features'

const dispatchMock = vi.hoisted(() =>
  vi.fn(async (_command: unknown): Promise<unknown> => []),
)

vi.mock('../../lib/ipc', () => ({ dispatch: dispatchMock }))

function featureOf(overrides: Partial<FeatureView> = {}): FeatureView {
  return {
    id: 'checkin',
    name: '签到',
    description: '每天签到给积分',
    defaultEnabled: true,
    commands: ['签到'],
    capabilities: ['state'],
    enabled: true,
    botEnabled: true,
    config: {},
    updatedAt: null,
    botUpdatedAt: null,
    ...overrides,
  }
}

beforeEach(() => {
  dispatchMock.mockReset()
})

afterEach(cleanup)

describe('ConversationFeatures', () => {
  it('按本会话 / Bot 默认 / 清单默认三层分组，覆盖取当前生效值', async () => {
    const overridden = featureOf({
      id: 'checkin',
      name: '签到',
      enabled: false,
      config: { pointsPerDay: 5 },
      updatedAt: 1_700_000_000_000,
      botUpdatedAt: 1_700_000_050_000,
    })
    const botInherited = featureOf({
      id: 'rules',
      name: '规则',
      defaultEnabled: true,
      botEnabled: false,
      enabled: false,
      updatedAt: null,
      botUpdatedAt: 1_700_000_060_000,
    })
    const manifestInherited = featureOf({
      id: 'help',
      name: '帮助',
      defaultEnabled: false,
      botEnabled: false,
      enabled: false,
      updatedAt: null,
      botUpdatedAt: null,
    })
    const rows = [overridden, botInherited, manifestInherited]
    let current = rows

    dispatchMock.mockImplementation(async (command: unknown) => {
      const typed = command as { type: string; featureId?: string; enabled?: boolean }
      if (typed.type === 'bot_features') return current
      if (typed.type === 'bot_feature_reset') {
        current = [
          {
            ...overridden,
            enabled: true,
            config: {},
            updatedAt: null,
            botUpdatedAt: 1_700_000_070_000,
          },
          botInherited,
          manifestInherited,
        ]
        return current
      }
      if (typed.type === 'bot_feature_set') {
        current = current.map((row) =>
          row.id === typed.featureId
            ? {
                ...row,
                enabled: typed.enabled ?? row.enabled,
                updatedAt: 1_700_000_100_000,
              }
            : row,
        )
        return current
      }
      return []
    })

    render(<ConversationFeatures botId="bot-1" conversationId="conv-1" />)

    expect(await screen.findByText('本会话覆盖（1 个）')).toBeTruthy()
    expect(screen.getByText('跟随 Bot 默认（1 个）')).toBeTruthy()
    expect(screen.getByText('跟随清单默认（1 个）')).toBeTruthy()

    fireEvent.click(screen.getByRole('button', { name: '恢复默认' }))
    await waitFor(() =>
      expect(dispatchMock).toHaveBeenCalledWith({
        type: 'bot_feature_reset',
        botId: 'bot-1',
        conversationId: 'conv-1',
        featureId: 'checkin',
      }),
    )
    expect(await screen.findByText(/本会话没有覆盖/)).toBeTruthy()
    expect(screen.getByText('跟随 Bot 默认（2 个）')).toBeTruthy()

    // 第二个「改为覆盖」是 Bot 层停用的规则；覆盖要取 botEnabled/effective=false，
    // 不能回到清单的 defaultEnabled=true。
    fireEvent.click(screen.getAllByRole('button', { name: '改为覆盖' })[1]!)
    await waitFor(() =>
      expect(dispatchMock).toHaveBeenCalledWith({
        type: 'bot_feature_set',
        botId: 'bot-1',
        conversationId: 'conv-1',
        featureId: 'rules',
        enabled: false,
        config: null,
      }),
    )
    expect(await screen.findByText('本会话覆盖（1 个）')).toBeTruthy()
  })
})
