import { defineConfig } from '@playwright/test'

/**
 * 桌面视觉回归只跑浏览器侧（vite preview）：
 *
 * - 不拉 Tauri / WebView2，截图的是真实构建产物 `dist/`，不是 dev server；
 * - 四个视图靠 `?view=` 切（`botdeck-shell.tsx` 的静态预览入口），
 *   和 `scripts/verify-desktop.ps1` 的真桌面验证互补；
 * - 用系统 Chrome（`channel: 'chrome'`）；CI 没有系统 Chrome 时退回 Playwright 自带
 *   Chromium，由 job 显式 `playwright install chromium`。
 * - Windows 像素基线需要和本机同一浏览器通道：CI 的 visual job 显式设置
 *   `HBOT_PLAYWRIGHT_CHANNEL=chrome`，避免 Ubuntu smoke 的 Chromium 误用 win32 基线。
 */
export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://localhost:4173',
    channel: process.env.HBOT_PLAYWRIGHT_CHANNEL ?? (process.env.CI ? undefined : 'chrome'),
    viewport: { width: 1920, height: 1080 },
    deviceScaleFactor: 1,
    locale: 'zh-CN',
    timezoneId: 'Asia/Shanghai',
    colorScheme: 'light',
    reducedMotion: 'reduce',
  },
  expect: {
    toHaveScreenshot: {
      maxDiffPixelRatio: 0.02,
      animations: 'disabled',
      caret: 'hide',
    },
  },
  webServer: {
    command: 'npm run preview -- --port 4173 --strictPort',
    url: 'http://localhost:4173',
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
})
