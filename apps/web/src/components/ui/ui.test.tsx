// @vitest-environment jsdom
import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, describe, expect, it } from 'vitest'
import { Button, EmptyState, InlineError, buttonClass } from './index'

afterEach(cleanup)

describe('共享 UI 原语', () => {
  it('Button 保留默认尺寸与变体类，不覆盖调用方 className', () => {
    render(
      <Button size="sm" variant="primary" className="extra">
        发送
      </Button>,
    )
    const button = screen.getByRole('button', { name: '发送' })
    expect(button.className).toBe('bd-btn bd-btn--sm bd-btn--primary extra')
    expect(button.getAttribute('type')).toBe('button')
  })

  it('buttonClass 不带空类名，danger / md 可组合', () => {
    expect(buttonClass('default', 'md')).toBe('bd-btn')
    expect(buttonClass('danger', 'sm')).toBe('bd-btn bd-btn--sm bd-btn--danger')
  })

  it('EmptyState 提供统一结构，InlineError 带 alert', () => {
    render(
      <>
        <EmptyState title="还没有内容">先建一个</EmptyState>
        <InlineError>失败了</InlineError>
      </>,
    )
    expect(screen.getByRole('heading', { name: '还没有内容' })).toBeTruthy()
    expect(screen.getByText('先建一个')).toBeTruthy()
    expect(screen.getByRole('alert').textContent).toBe('失败了')
  })
})
