// @vitest-environment jsdom
/**
 * 人工工单面板：看得见 + 只做状态收口。
 *
 * 状态写入必须带操作前读到的 `expectedStatus`；这里钉住“结束 / 撤销 / 重新打开”
 * 三个动作、成功后的回读信号，以及冲突错误不被吞掉。
 */

import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  setTicketStatus: vi.fn(),
  invalidate: vi.fn(),
}))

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
  {
    id: 'CDEMO004',
    conversationId: 'conv-4',
    senderId: '10004',
    text: '转人工',
    reason: '转人工',
    status: 'claimed',
    createdAt: 1_400_000_000_000,
  },
])

vi.mock('../../lib/hub-api', () => ({
  setTicketStatus: mocks.setTicketStatus,
}))

vi.mock('../../lib/job-snapshot', () => ({
  useJobSnapshot: () => ({
    botId: 'bot-1',
    jobs: [],
    waits: [],
    tickets,
    error: null,
    loaded: true,
  }),
  invalidateJobSnapshot: mocks.invalidate,
}))

import { TicketsBoard } from './tickets-board'

function ticketRow(id: string): HTMLElement {
  const row = screen.getByText(id).closest('li')
  if (row === null) throw new Error(`缺少工单行 ${id}`)
  return row
}

beforeEach(() => {
  mocks.setTicketStatus.mockReset()
  mocks.invalidate.mockReset()
})

afterEach(() => {
  cleanup()
})

describe('TicketsBoard', () => {
  it('列出工单、待接入计数与状态动作', () => {
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    expect(screen.getByTestId('tickets-board')).toBeTruthy()
    expect(
      screen.getByText(
        '客服 Bot · 待接入 1 条 · 处理中 1 条；结束、撤销、退回或重新打开后会立即回读，并同步人工接管状态。',
      ),
    ).toBeTruthy()
    expect(screen.getByText('TDEMO001')).toBeTruthy()
    expect(screen.getByText('我要投诉，东西一直没发货')).toBeTruthy()
    expect(screen.getByText('TDEMO002')).toBeTruthy()
    expect(screen.getByText('RDEMO003')).toBeTruthy()
    expect(screen.getByText('CDEMO004')).toBeTruthy()
    expect(screen.getByText('待接入')).toBeTruthy()
    expect(screen.getByText('处理中')).toBeTruthy()
    expect(screen.getByText('已结束')).toBeTruthy()
    expect(screen.getByText('已撤销')).toBeTruthy()

    expect(screen.getAllByRole('button', { name: '标记结束' })).toHaveLength(2)
    expect(screen.getByRole('button', { name: '标记撤销' })).toBeTruthy()
    expect(screen.getByRole('button', { name: '退回待接入' })).toBeTruthy()
    expect(screen.getAllByRole('button', { name: '重新打开' })).toHaveLength(2)
  })

  it('结束工单带旧状态做并发保护，成功后请求回读', async () => {
    mocks.setTicketStatus.mockResolvedValue({ ...tickets[0], status: 'closed' })
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    fireEvent.click(within(ticketRow('TDEMO001')).getByRole('button', { name: '标记结束' }))

    await waitFor(() =>
      expect(mocks.setTicketStatus).toHaveBeenCalledWith('bot-1', 'TDEMO001', 'closed', 'open'),
    )
    expect(await screen.findByText('已把「TDEMO001」标记为已结束。')).toBeTruthy()
    expect(mocks.invalidate).toHaveBeenCalledTimes(1)
  })

  it('撤销与重新打开走同一状态守卫', async () => {
    mocks.setTicketStatus.mockResolvedValue({ ...tickets[2], status: 'open' })
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    fireEvent.click(screen.getByRole('button', { name: '标记撤销' }))
    await waitFor(() =>
      expect(mocks.setTicketStatus).toHaveBeenCalledWith('bot-1', 'TDEMO001', 'cancelled', 'open'),
    )

    mocks.setTicketStatus.mockResolvedValue({ ...tickets[2], status: 'open' })
    const reopen = screen.getAllByRole('button', { name: '重新打开' })
    const cancelledTicket = reopen[1]
    if (!cancelledTicket) throw new Error('缺少已撤销工单的重新打开按钮')
    fireEvent.click(cancelledTicket)
    await waitFor(() =>
      expect(mocks.setTicketStatus).toHaveBeenCalledWith('bot-1', 'RDEMO003', 'open', 'cancelled'),
    )
    expect(await screen.findByText('已重新打开「RDEMO003」。')).toBeTruthy()
  })

  it('处理中的工单能直接结束，旧状态带 claimed', async () => {
    mocks.setTicketStatus.mockResolvedValue({ ...tickets[3], status: 'closed' })
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    const row = screen.getByText('CDEMO004').closest('li')
    if (row === null) throw new Error('缺少处理中工单行')
    fireEvent.click(within(row).getByRole('button', { name: '标记结束' }))

    await waitFor(() =>
      expect(mocks.setTicketStatus).toHaveBeenCalledWith('bot-1', 'CDEMO004', 'closed', 'claimed'),
    )
    expect(await screen.findByText('已把「CDEMO004」标记为已结束。')).toBeTruthy()
  })

  it('处理中的工单可退回待接入，文案区分重新打开', async () => {
    mocks.setTicketStatus.mockResolvedValue({ ...tickets[3], status: 'open' })
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    fireEvent.click(within(ticketRow('CDEMO004')).getByRole('button', { name: '退回待接入' }))

    await waitFor(() =>
      expect(mocks.setTicketStatus).toHaveBeenCalledWith('bot-1', 'CDEMO004', 'open', 'claimed'),
    )
    expect(await screen.findByText('已把「CDEMO004」退回待接入。')).toBeTruthy()
  })

  it('并发冲突显示错误，不假装成功', async () => {
    mocks.setTicketStatus.mockRejectedValue(new Error('工单状态已经变成 closed，请刷新后再操作'))
    render(<TicketsBoard botId="bot-1" botName="客服 Bot" />)

    fireEvent.click(within(ticketRow('TDEMO001')).getByRole('button', { name: '标记结束' }))

    expect(await screen.findByRole('alert')).toHaveProperty(
      'textContent',
      '工单状态已经变成 closed，请刷新后再操作',
    )
    expect(mocks.invalidate).not.toHaveBeenCalled()
    expect(screen.queryByRole('status')).toBeNull()
  })

  it('没有选中 Bot 时不做假数据', () => {
    render(<TicketsBoard botId="" botName="未选择 Bot" />)
    expect(screen.getByText('还没有选中的 Bot。')).toBeTruthy()
  })
})
