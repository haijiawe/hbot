// @vitest-environment jsdom
/**
 * 能力声明页：先看已声明，未声明收进可展开的明细；保存按钮打开编辑器前，页面必须先把“声明了什么”读对。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { parseManifest } from '../../lib/bot-manifest'
import { HBOT_JSON } from '../../lib/mock-state'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { CapabilitiesView } from './capabilities-view'

const parsed = parseManifest(HBOT_JSON)
if (!parsed.ok) throw new Error(parsed.reason)
const INITIAL_WORKSPACE = useWorkspaceStore.getState()
const INITIAL_RUN = useRunStore.getState()

beforeEach(() => {
  useWorkspaceStore.setState(INITIAL_WORKSPACE, true)
  useRunStore.setState(INITIAL_RUN, true)
  useWorkspaceStore.setState({
    projectRoot: 'C:/demo',
    manifest: parsed.view,
    manifestError: null,
    refreshManifest: vi.fn().mockResolvedValue(undefined),
  })
  useRunStore.setState({ botId: 'demo-bot', bots: [] })
})

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

describe('CapabilitiesView', () => {
  it('默认只展开已声明，未声明明细收起且能展开', async () => {
    render(<CapabilitiesView />)

    await waitFor(() => expect(screen.getByText('状态 KV')).toBeTruthy())
    expect(screen.getByText('消息历史')).toBeTruthy()
    expect(screen.getByText('2 / 12 已声明')).toBeTruthy()
    expect(screen.getByText('capabilities.state.kv')).toBeTruthy()
    expect(screen.queryByText('capabilities.state.kv：')).toBeNull()

    const details = screen.getByText('未声明 10 项').closest('details')
    const summary = details?.querySelector('summary')
    expect(details).not.toBeNull()
    expect(summary).not.toBeNull()
    expect(details?.open).toBe(false)

    fireEvent.click(summary as HTMLElement)
    expect(details?.open).toBe(true)
    expect(screen.getByText('hbot.json 里没有 capabilities.state.sql')).toBeTruthy()
  })

  it('重读清单会重新请求 manifest', async () => {
    render(<CapabilitiesView />)
    const refresh = useWorkspaceStore.getState().refreshManifest
    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(1))

    fireEvent.click(screen.getByRole('button', { name: '重读清单' }))
    expect(refresh).toHaveBeenCalledTimes(2)
  })
})
