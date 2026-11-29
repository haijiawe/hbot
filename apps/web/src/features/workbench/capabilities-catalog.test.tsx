// @vitest-environment jsdom
/**
 * 能力面目录 tab：三张表都必须标来源、失败时报原文，不能把“读不到”画成“没有”。
 */

import { cleanup, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { getPlatformCatalog, listAgentTools, listPlugins } from '../../lib/hub-api'
import { CapabilitiesCatalog } from './capabilities-catalog'

vi.mock('../../lib/hub-api', () => ({
  listPlugins: vi.fn(),
  getPlatformCatalog: vi.fn(),
  listAgentTools: vi.fn(),
}))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

describe('CapabilitiesCatalog', () => {
  it('运行时插件表显示启停、工具与目录来源', async () => {
    vi.mocked(listPlugins).mockResolvedValue([
      {
        id: 'kb-answer',
        name: '知识回答',
        version: '1.0.0',
        description: '示例插件',
        enabled: true,
        valid: true,
        error: null,
        tools: [
          {
            id: 'ask',
            label: '问答',
            description: '输入问题',
            risk: 'read',
            transport: 'command',
            timeoutMs: 5000,
            hasSchema: true,
          },
        ],
        dir: '.hbot/plugins/kb-answer',
      },
    ])

    render(<CapabilitiesCatalog tab="plugins" />)
    await waitFor(() => expect(screen.getByText('知识回答')).toBeTruthy())
    expect(screen.getByText('已启用')).toBeTruthy()
    expect(screen.getByText('问答（read/command）')).toBeTruthy()
    expect(screen.getByText('.hbot/plugins/kb-answer')).toBeTruthy()
  })

  it('平台目录原样显示“仅目录”与 note，不画成可用', async () => {
    vi.mocked(getPlatformCatalog).mockResolvedValue([
      {
        id: 'qq',
        name: 'QQ',
        status: 'catalog',
        adapter: null,
        connectionFields: ['token'],
        capabilities: [],
        note: '目录可见、运行时不可用',
      },
    ])

    render(<CapabilitiesCatalog tab="platforms" />)
    await waitFor(() => expect(screen.getAllByText('QQ').length).toBeGreaterThan(0))
    expect(screen.getByText('仅目录')).toBeTruthy()
    expect(screen.getAllByText(/目录可见、运行时不可用/).length).toBeGreaterThan(0)
  })

  it('Agent 工具表区分内置与插件，并保留后端说明', async () => {
    vi.mocked(listAgentTools).mockResolvedValue({
      tools: [
        { name: 'read_file', source: 'builtin', description: '读文件', risk: 'read' },
        {
          name: 'plugin__kb__ask',
          source: 'plugin',
          description: '问知识库',
          risk: 'read',
        },
      ],
      note: '只列本轮会装配的工具',
    })

    render(<CapabilitiesCatalog tab="tools" />)
    await waitFor(() => expect(screen.getByText('read_file')).toBeTruthy())
    expect(screen.getByText('内置')).toBeTruthy()
    expect(screen.getByText('插件')).toBeTruthy()
    expect(screen.getByText('只列本轮会装配的工具')).toBeTruthy()
  })

  it('读取失败时报错误原文，不显示空表', async () => {
    vi.mocked(listPlugins).mockRejectedValue(new Error('没有打开的项目'))
    render(<CapabilitiesCatalog tab="plugins" />)
    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('没有打开的项目'))
    expect(screen.queryByText(/没有已安装的运行时插件/)).toBeNull()
  })
})
