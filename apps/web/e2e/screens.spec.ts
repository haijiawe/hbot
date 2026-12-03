import { expect, test } from '@playwright/test'

/**
 * E-02 桌面视觉回归：四视图 + 390 首页。
 *
 * 只截内容区 `main`，不比较状态栏/侧栏像素；阈值 2%。
 * 第一次跑会写基线，之后 `pnpm e2e:screens` 只做比较；
 * 要接受有意改动时跑 `pnpm e2e:update`。
 */
const VIEWS = [
  { id: 'hub', label: '启动台' },
  { id: 'studio', label: 'Bot 工坊' },
  { id: 'project', label: '工坊项目' },
  { id: 'code', label: '代码编辑器' },
] as const

for (const view of VIEWS) {
  test(`${view.label} 1920 内容区`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 })
    await page.goto(`/?view=${view.id}`)
    const main = page.locator('main.bd-main')
    await expect(main).toBeVisible()
    await page.waitForLoadState('networkidle')
    await expect(main).toHaveScreenshot(`${view.id}-1920.png`)
  })
}

test('首页 390 无横向溢出', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await page.goto('/?view=hub')
  const main = page.locator('main.bd-main')
  await expect(main).toBeVisible()
  await page.waitForLoadState('networkidle')

  const overflow = await page.evaluate(() => {
    const root = document.documentElement
    return {
      scrollWidth: root.scrollWidth,
      clientWidth: root.clientWidth,
    }
  })
  expect(
    overflow.scrollWidth,
    `390 宽出现横向滚动：${overflow.scrollWidth} > ${overflow.clientWidth}`,
  ).toBeLessThanOrEqual(overflow.clientWidth)

  await expect(main).toHaveScreenshot('hub-390.png')
})

test('启动台 1440 内容区', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/?view=hub')
  const main = page.locator('main.bd-main')
  await expect(main).toBeVisible()
  await page.waitForLoadState('networkidle')
  await expect(main).toHaveScreenshot('hub-1440.png')
})

test('启动台 1440 深色内容区', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/?view=hub')
  const main = page.locator('main.bd-main')
  await expect(main).toBeVisible()
  await page.waitForLoadState('networkidle')
  await page.getByRole('button', { name: '深色主题' }).click()
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect(main).toHaveScreenshot('hub-1440-dark.png')
})
