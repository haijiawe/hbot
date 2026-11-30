// @vitest-environment jsdom
/**
 * 声明/授权编辑器：常用开关要真的写进 capabilities，坏 JSON 不能发命令。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { saveBotManifest } from '../../lib/hub-api'
import { ManifestEditor } from './manifest-editor'

vi.mock('../../lib/hub-api', () => ({
  saveBotManifest: vi.fn(),
}))

afterEach(() => {
  cleanup()
  vi.clearAllMocks()
})

describe('ManifestEditor', () => {
  it('勾选布尔能力后只提交合并后的 capabilities 与 permissions', async () => {
    vi.mocked(saveBotManifest).mockResolvedValue({
      capabilities: ['ai', 'kv'],
      manifestHash: 'new-hash',
      restartRequired: false,
    })
    const onSaved = vi.fn()
    render(
      <ManifestEditor
        botId="bot-1"
        baseHash="old-hash"
        capabilities={{ state: { kv: true } }}
        permissions={{ http: ['api.example.com'] }}
        onSaved={onSaved}
        onCancel={() => {}}
      />,
    )

    fireEvent.click(screen.getByLabelText(/模型调用/))
    fireEvent.click(screen.getByRole('button', { name: '校验并保存' }))

    await waitFor(() => expect(onSaved).toHaveBeenCalled())
    expect(saveBotManifest).toHaveBeenCalledWith(
      'bot-1',
      { state: { kv: true }, ai: true },
      { http: ['api.example.com'] },
      'old-hash',
    )
    expect(onSaved).toHaveBeenCalledWith({
      capabilities: ['ai', 'kv'],
      manifestHash: 'new-hash',
      restartRequired: false,
    })
  })

  it('高级 JSON 不合法时停在本地，不发保存命令', async () => {
    render(
      <ManifestEditor
        botId="bot-1"
        baseHash={null}
        capabilities={{ state: { kv: true } }}
        permissions={{}}
        onSaved={() => {}}
        onCancel={() => {}}
      />,
    )

    fireEvent.click(screen.getByText('高级 JSON（定时器 / 作业 / Webhook / 通知）'))
    const areas = screen.getAllByRole('textbox')
    fireEvent.change(areas[areas.length - 2]!, { target: { value: '{oops' } })
    fireEvent.click(screen.getByRole('button', { name: '校验并保存' }))

    await waitFor(() => expect(screen.getByRole('alert').textContent).toContain('capabilities'))
    expect(screen.getByRole('alert').textContent).toContain('不是合法 JSON')
    expect(saveBotManifest).not.toHaveBeenCalled()
  })
})
