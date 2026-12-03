import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test } from '@playwright/test'

/**
 * 真实浏览器的可访问性闸门。
 *
 * jsdom 里的 axe 拿不到布局，`color-contrast` 与 `scrollable-region-focusable`
 * 这类规则会失真；这里在真实 Chrome/Chromium 上扫构建产物，补上那一半。
 * 只拦 critical / serious：minor 仍记录在报告里，但不拖住交付。
 */
const axeSource = readFileSync(fileURLToPath(new URL('../node_modules/axe-core/axe.min.js', import.meta.url)), 'utf8')

interface AuditCase {
  name: string
  url: string
  width: number
  height: number
  dark?: boolean
}

const CASES: readonly AuditCase[] = [
  { name: '启动台 1440 浅色', url: '/?view=hub', width: 1440, height: 900 },
  { name: '启动台 1440 深色', url: '/?view=hub', width: 1440, height: 900, dark: true },
  { name: '启动台 390 浅色', url: '/?view=hub', width: 390, height: 844 },
  { name: 'Bot 工坊 1440 浅色', url: '/?view=studio', width: 1440, height: 900 },
  { name: '工坊项目 1440 浅色', url: '/?view=project', width: 1440, height: 900 },
  { name: '代码编辑器 1440 浅色', url: '/?view=code', width: 1440, height: 900 },
]

for (const auditCase of CASES) {
  test(`${auditCase.name}没有 axe 严重 / 致命可访问性问题`, async ({ page }) => {
    await page.setViewportSize({ width: auditCase.width, height: auditCase.height })
    await page.goto(auditCase.url)
    await expect(page.locator('main.bd-main')).toBeVisible()
    await page.waitForLoadState('networkidle')
    if (auditCase.dark) {
      await page.getByRole('button', { name: '深色主题' }).click()
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
    }
    await page.addScriptTag({ content: axeSource })

    const blocking = await page.evaluate(async () => {
      const report = await globalThis.axe.run(document, {
        runOnly: { type: 'tag', values: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'] },
      })
      return report.violations
        .filter((violation) => violation.impact === 'critical' || violation.impact === 'serious')
        .map((violation) => ({
          id: violation.id,
          impact: violation.impact,
          help: violation.help,
          targets: violation.nodes.map((node) => node.target.join(' ')),
        }))
    })

    expect(blocking, JSON.stringify(blocking, null, 2)).toEqual([])
  })
}
