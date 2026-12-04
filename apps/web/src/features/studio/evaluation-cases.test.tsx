// @vitest-environment jsdom
/** 评测用例编辑器：读取真实文件形状、编辑后整体保存，并带版本哈希。 */

import { cleanup, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { EvaluationCasesView } from '../../lib/ipc'
import { readEvaluationCases, saveEvaluationCases } from '../../lib/hub-api'
import { useRunStore } from '../../stores/run-store'
import { EvaluationSurface } from './studio-pages'

const initial: EvaluationCasesView = {
  path: '.hbot/eval/cases.json',
  cases: [{ name: '退款', query: '退款多久到账？', expect: ['3 个工作日'] }],
  hash: 'hash-1',
}

vi.mock('../../lib/hub-api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/hub-api')>()
  return {
    ...actual,
    readEvaluationCases: vi.fn(async () => initial),
    saveEvaluationCases: vi.fn(async (cases: EvaluationCasesView['cases']) => ({
      path: '.hbot/eval/cases.json',
      cases,
      hash: 'hash-2',
    })),
  }
})

beforeEach(() => {
  useRunStore.setState({ botId: 'bot-1' })
})

afterEach(cleanup)

describe('评测用例编辑器', () => {
  it('读取已有用例，新增后整体保存并刷新哈希', async () => {
    const user = userEvent.setup()
    render(<EvaluationSurface />)

    const query = await screen.findByDisplayValue('退款多久到账？')
    expect(query).toBeTruthy()
    expect(screen.getByDisplayValue('3 个工作日')).toBeTruthy()

    await user.click(screen.getAllByRole('button', { name: '新增用例' })[0]!)
    const queries = screen.getAllByPlaceholderText('用户会怎么问？')
    await user.type(queries[1]!, '发票怎么开？')

    await user.click(screen.getByRole('button', { name: '保存用例' }))

    await waitFor(() => expect(vi.mocked(saveEvaluationCases)).toHaveBeenCalledTimes(1))
    const [cases, hash] = vi.mocked(saveEvaluationCases).mock.calls[0]!
    expect(hash).toBe('hash-1')
    expect(cases).toHaveLength(2)
    expect(cases[1]?.query).toBe('发票怎么开？')
    expect(await screen.findByText(/已保存 2 条用例/)).toBeTruthy()
    expect(vi.mocked(readEvaluationCases)).toHaveBeenCalledTimes(1)
  })
})
