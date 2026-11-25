// @vitest-environment jsdom
/**
 * BotDeck 状态栏：错误通道与提示必须是**唯一且可关闭**的。
 *
 * 旧 IDE 状态栏还兼着第二个启停入口；单壳把启停收敛到 header / 页面主按钮，
 * 这里只钉它仍然负责的两件事：运行错误、工作区错误、一次性提示。
 */

import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'
import { BotDeckStatusBar } from './botdeck-status-bar'

beforeEach(() => {
  useRunStore.setState({ botId: 'bot-1', bots: [], status: 'stopped', error: null })
  useWorkspaceStore.setState({
    error: null,
    projectRoot: null,
    rootName: '',
    activePath: null,
    tabs: [],
  })
})

afterEach(cleanup)

describe('BotDeckStatusBar：错误与提示', () => {
  it('run 错误以 role=alert 显示，dismiss 后消失', async () => {
    const user = userEvent.setup()
    useRunStore.setState({ error: '启动失败：-32002 清单不合法' })
    render(<BotDeckStatusBar view="hub" studioPage="overview" notice={null} />)

    expect(screen.getByRole('alert').textContent).toContain('-32002')
    await user.click(screen.getByLabelText('关闭运行错误'))
    expect(useRunStore.getState().error).toBeNull()
    expect(screen.queryByRole('alert')).toBeNull()
  })

  it('两个 store 的错误并列渲染，各自 dismiss 互不牵连', async () => {
    const user = userEvent.setup()
    useRunStore.setState({ error: '运行错' })
    useWorkspaceStore.setState({ error: '工作区错' })
    render(<BotDeckStatusBar view="hub" studioPage="overview" notice={null} />)

    expect(screen.getAllByRole('alert')).toHaveLength(2)
    await user.click(screen.getByLabelText('关闭工作区错误'))
    expect(useWorkspaceStore.getState().error).toBeNull()
    expect(useRunStore.getState().error).toBe('运行错')
    expect(screen.getAllByRole('alert')).toHaveLength(1)
  })

  it('一次性提示用 status 渲染，不冒充错误', () => {
    render(
      <BotDeckStatusBar view="hub" studioPage="overview" notice="已复制项目路径" />,
    )
    expect(screen.getByRole('status').textContent).toBe('已复制项目路径')
    expect(screen.queryByRole('alert')).toBeNull()
  })
})
