// @vitest-environment jsdom
/** 主工作区错误边界的路由级重置：换页面后不应继续停在上一页的崩溃卡片上。 */

import { render, screen } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ErrorBoundary } from './error-boundary'

let shouldThrow = true

beforeEach(() => {
  // React 会把捕获到的渲染错误打到 console.error；这是测试故意制造的，不污染输出。
  vi.spyOn(console, 'error').mockImplementation(() => {})
})

afterEach(() => {
  vi.restoreAllMocks()
})

function Bomb(): React.ReactNode {
  if (shouldThrow) throw new Error('boom')
  return <div>正常内容</div>
}

describe('ErrorBoundary resetKey', () => {
  it('resetKey 变化时清掉错误现场并重新渲染子节点', () => {
    shouldThrow = true
    const view = render(
      <ErrorBoundary name="主工作区" resetKey="hub:overview">
        <Bomb />
      </ErrorBoundary>,
    )
    expect(screen.getByRole('alert')).toBeTruthy()

    shouldThrow = false
    view.rerender(
      <ErrorBoundary name="主工作区" resetKey="hub:logs">
        <Bomb />
      </ErrorBoundary>,
    )
    expect(screen.getByText('正常内容')).toBeTruthy()
  })
})
