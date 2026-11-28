// @vitest-environment jsdom
/**
 * 人工工单面板：只负责「看得见」，不提供接管按钮。
 *
 * 这里故意不点任何交互 —— 只读是产品约束，不是暂时没写。
 */

import { render, screen } from '@testing-library/react'
import { describe, expect, it, vi } from 'vitest'

const tickets = vi.hoisted(() => [
  {
    id: 'TDEMO001',
    conversationId: 'conv-1',
    senderId: '10001',
    text: '我要投诉，东西一直没发货',
    reason: '命中高风险关键词',
    status: 'open',
    createdAt: 1_700_000_000_000,
  },
  {
    id: 'TDEMO002',
    conversationId: 'conv-2',
    senderId: '10002',
    text: '账号被盗了',
    reason: '命中高风险关键词',
    status: 'closed',
    createdAt: 1_600_000_000_000,
  },
  {
    id: 'RDEMO003',
    conversationId: 'conv-3',
    senderId: '10003',
    text: '类型：退款\n事项：订单 A123，申请退款',
    reason: '流程：退款',
    status: 'cancelled',
    createdAt: 1_500_000_000_000,
  },
])

vi.mock('../../lib/job-snapshot', () => ({
  useJobSnapshot: () => ({
    botId: 'bot-1',
    jobs: [],
    waits: [],
    tickets,
    error: null,
    loaded: true,
  }),
}))

import { TicketsBoard } from './tickets-board'

describe('TicketsBoard', () => {
  it('列出工单、待接入计数与只读约束', () => {
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    expect(screen.getByTestId('tickets-board')).toBeTruthy()
    expect(screen.getByText('客服 Bot · 待接入 1 条；只读，不会改人工状态。')).toBeTruthy()
    expect(screen.getByText('TDEMO001')).toBeTruthy()
    expect(screen.getByText('我要投诉，东西一直没发货')).toBeTruthy()
    expect(screen.getByText('TDEMO002')).toBeTruthy()
    expect(screen.getByText('RDEMO003')).toBeTruthy()
    expect(screen.getByText('待接入')).toBeTruthy()
    expect(screen.getByText('已结束')).toBeTruthy()
    expect(screen.getByText('已撤销')).toBeTruthy()
    expect(screen.queryAllByRole('button')).toHaveLength(0)
  })

  it('没有选中 Bot 时不做假数据', () => {
    render(<TicketsBoard botId="" botName="未选择 Bot" />)
    expect(screen.getByText('还没有选中的 Bot。')).toBeTruthy()
  })
})
