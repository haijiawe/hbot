import { afterEach, describe, expect, it, vi } from 'vitest'

import { confirmLeaveGuard, registerNavigationGuard } from './navigation-guard'

afterEach(() => {
  // 每个用例都注销自己；这一行兜底，避免失败用例把守卫留给下一个文件。
  registerNavigationGuard(() => true)()
})

describe('navigation-guard', () => {
  it('没有注册守卫时允许离开', () => {
    expect(confirmLeaveGuard()).toBe(true)
  })

  it('注册后按守卫结果决定，注销后恢复允许', () => {
    const guard = vi.fn(() => false)
    const unregister = registerNavigationGuard(guard)

    expect(confirmLeaveGuard()).toBe(false)
    expect(guard).toHaveBeenCalledTimes(1)

    unregister()
    expect(confirmLeaveGuard()).toBe(true)
  })

  it('后注册的守卫覆盖前一个；旧注销函数不会误删新守卫', () => {
    const first = vi.fn(() => false)
    const second = vi.fn(() => true)
    const unregisterFirst = registerNavigationGuard(first)
    registerNavigationGuard(second)

    expect(confirmLeaveGuard()).toBe(true)
    unregisterFirst()
    expect(confirmLeaveGuard()).toBe(true)
    expect(second).toHaveBeenCalled()
  })
})
