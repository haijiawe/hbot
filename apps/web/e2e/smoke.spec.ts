import { expect, test, type Page } from '@playwright/test'

/**
 * CI 的非像素冒烟：只验证真实构建产物能起、四个视图能冷启动、URL 状态能恢复、
 * 390 不横向溢出。视觉基线是 win32 命名的，像素比较留给本机/Windows job，
 * 这里不把字体/Chrome 版本差异变成假红。
 */

const VIEWS = ['hub', 'studio', 'project', 'code'] as const

async function open(page: Page, url: string): Promise<string[]> {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.goto(url)
  await expect(page.locator('main.bd-main')).toBeVisible()
  await page.waitForLoadState('networkidle')
  return errors
}

for (const view of VIEWS) {
  test(`${view} 能冷启动且没有页面级异常`, async ({ page }) => {
    const errors = await open(page, `/?view=${view}`)
    // 顶栏已降级为非标题元素：每个视图必须恰好有一个 h1。
    await expect(page.locator('main.bd-main h1')).toHaveCount(1)
    expect(errors).toEqual([])
  })
}

test('查询串能恢复启动台子页', async ({ page }) => {
  const errors = await open(page, '/?view=hub&hub=logs')
  await expect(page.getByRole('heading', { level: 1, name: '运行日志' })).toBeVisible()
  expect(errors).toEqual([])
})

test('390 宽不出现横向滚动', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page, '/?view=hub')
  const overflow = await page.evaluate(() => ({
    scrollWidth: document.documentElement.scrollWidth,
    clientWidth: document.documentElement.clientWidth,
  }))
  expect(overflow.scrollWidth).toBeLessThanOrEqual(overflow.clientWidth)
})
