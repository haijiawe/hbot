// @vitest-environment jsdom
/**
 * 工坊元数据编辑器：列表编辑 + patch 合并 + 冲突提示。
 *
 * 这里钉的是 UI 真实提交的形状，不去复刻核心的长度/状态校验；那部分由
 * `studio_state` 的 Rust 单测负责。保存后必须再拉一次项目快照，不能只改本地 state。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { StudioProjectView } from '../../lib/ipc'

const patchStudioProject = vi.fn()

vi.mock('../../lib/hub-api', () => ({
  patchStudioProject: (...args: unknown[]) => patchStudioProject(...args),
}))

import { StudioAutoSummary, StudioBriefEditor, StudioCheckEditor, StudioPlanEditor } from './studio-meta'

function snapshot(overrides: Partial<StudioProjectView> = {}): StudioProjectView {
  return {
    projectRoot: 'C:/work/demo',
    projectName: 'demo',
    fileCount: 2,
    manifest: null,
    manifestError: null,
    bots: [],
    surface: 'workbench',
    brief: '旧简述',
    success: '旧验收',
    version: 'v0',
    channels: ['客服群'],
    limits: [{ key: '日 token', value: '200k' }],
    policy: '旧策略',
    plan: [{ id: 'p1', title: '第一步', status: 'doing', note: '' }],
    artifacts: [],
    checks: [],
    agentSteps: [],
    derivedArtifacts: [],
    derivedChecks: [],
    studioHash: 'studio-1',
    studioError: null,
    ...overrides,
  }
}

beforeEach(() => {
  patchStudioProject.mockReset()
  patchStudioProject.mockResolvedValue({ surface: 'workbench', studioHash: 'studio-2' })
})

afterEach(cleanup)

describe('StudioBriefEditor', () => {
  it('渠道是列表增删，不提交逗号分隔字符串', async () => {
    const onReload = vi.fn(async () => {})
    render(<StudioBriefEditor snapshot={snapshot()} onReload={onReload} />)

    fireEvent.click(screen.getByRole('button', { name: '添加渠道' }))
    const inputs = screen.getAllByPlaceholderText('例如 客服群 / 官网入口')
    fireEvent.change(inputs[1]!, { target: { value: '官网入口' } })
    fireEvent.click(screen.getAllByRole('button', { name: '删除' })[0]!)
    fireEvent.click(screen.getByRole('button', { name: '保存元数据' }))

    await waitFor(() => expect(patchStudioProject).toHaveBeenCalledTimes(1))
    expect(patchStudioProject.mock.calls[0]![0]).toMatchObject({
      baseHash: 'studio-1',
      channels: ['官网入口'],
    })
    expect(onReload).toHaveBeenCalledTimes(1)
  })

  it('预算行编辑 value 后整份提交 limits', async () => {
    const onReload = vi.fn(async () => {})
    render(<StudioBriefEditor snapshot={snapshot()} onReload={onReload} />)

    fireEvent.change(screen.getByPlaceholderText('例如 200k'), { target: { value: '300k' } })
    fireEvent.click(screen.getByRole('button', { name: '保存元数据' }))

    await waitFor(() => expect(patchStudioProject).toHaveBeenCalledTimes(1))
    expect(patchStudioProject.mock.calls[0]![0].limits).toEqual([{ key: '日 token', value: '300k' }])
  })

  it('版本冲突时显示错误，不刷新快照', async () => {
    patchStudioProject.mockRejectedValueOnce(new Error('studio.json 已被其他窗口修改'))
    const onReload = vi.fn(async () => {})
    render(<StudioBriefEditor snapshot={snapshot()} onReload={onReload} />)

    fireEvent.change(screen.getByDisplayValue('v0'), { target: { value: 'v1' } })
    fireEvent.click(screen.getByRole('button', { name: '保存元数据' }))

    expect(await screen.findByRole('alert')).toHaveProperty(
      'textContent',
      'studio.json 已被其他窗口修改',
    )
    expect(onReload).not.toHaveBeenCalled()
  })
})

describe('StudioPlanEditor', () => {
  it('新增步骤、切换状态后提交数组', async () => {
    const onReload = vi.fn(async () => {})
    render(<StudioPlanEditor snapshot={snapshot()} onReload={onReload} />)

    fireEvent.click(screen.getByRole('button', { name: '添加步骤' }))
    fireEvent.change(screen.getAllByPlaceholderText('步骤标题')[1]!, { target: { value: '第二步' } })
    fireEvent.change(screen.getAllByRole('combobox')[1]!, { target: { value: 'done' } })
    fireEvent.click(screen.getByRole('button', { name: '保存计划' }))

    await waitFor(() => expect(patchStudioProject).toHaveBeenCalledTimes(1))
    const plan = patchStudioProject.mock.calls[0]![0].plan
    expect(plan).toHaveLength(2)
    expect(plan[0]!).toMatchObject({ id: 'p1', status: 'doing' })
    expect(plan[1]!).toMatchObject({ title: '第二步', status: 'done' })
  })
})

describe('StudioCheckEditor', () => {
  it('空名检查不提交，状态保持后端允许的枚举', async () => {
    const onReload = vi.fn(async () => {})
    render(<StudioCheckEditor snapshot={snapshot({ checks: [{ id: 'c1', name: '启动', status: 'unknown', detail: '' }] })} onReload={onReload} />)

    fireEvent.change(screen.getByRole('combobox'), { target: { value: 'pass' } })
    fireEvent.click(screen.getByRole('button', { name: '保存检查' }))

    await waitFor(() => expect(patchStudioProject).toHaveBeenCalledTimes(1))
    expect(patchStudioProject.mock.calls[0]![0].checks).toEqual([
      { id: 'c1', name: '启动', status: 'pass', detail: '' },
    ])
  })
})

describe('StudioAutoSummary', () => {
  it('只读展示自动步骤、制品与检查，来源和时间都可见', () => {
    const onOpenCode = vi.fn()
    render(
      <StudioAutoSummary
        snapshot={snapshot({
          agentSteps: [
            {
              id: 'tool-1',
              sessionId: 'session-1',
              title: 'write_file',
              status: 'succeeded',
              detail: 'src/main.ts',
              at: Date.now() - 60_000,
            },
          ],
          derivedArtifacts: [
            {
              id: 'release-v1',
              path: '',
              kind: 'release',
              source: 'release_list',
              note: '2 个文件 · 120 字节 · abc',
              at: Date.now() - 120_000,
            },
            {
              id: 'agent-edit-tool-1',
              path: 'src/main.ts',
              kind: 'agent-edit',
              source: 'agent',
              note: 'Agent · write_file',
              at: Date.now() - 60_000,
            },
          ],
          derivedChecks: [
            {
              id: 'evaluation-bot-1',
              name: '评测 · 客服',
              status: 'pass',
              source: 'evaluation',
              detail: '通过 2/2；失败 0',
              at: Date.now() - 30_000,
            },
          ],
        })}
        onOpenCode={onOpenCode}
      />,
    )

    expect(screen.getByText('Agent 执行步骤（1）')).toBeTruthy()
    expect(screen.getByText(/write_file/)).toBeTruthy()
    expect(screen.getByText('自动制品（2）')).toBeTruthy()
    expect(screen.getByText('release_list + agent 文件变更')).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '打开' }))
    expect(onOpenCode).toHaveBeenCalledWith('src/main.ts')
    expect(screen.getByText('自动检查（1）')).toBeTruthy()
    expect(screen.getByText('health + evaluation')).toBeTruthy()
    expect(screen.getByText(/评测 · 客服/)).toBeTruthy()
  })
})
