import { defineConfig } from '@playwright/test'

/**
 * 桌面视觉回归只跑浏览器侧（vite preview）：
 *
 * - 不拉 Tauri / WebView2，截图的是真实构建产物 `dist/`，不是 dev server；
 * - 四个视图靠 `?view=` 切（`botdeck-shell.tsx` 的静态预览入口），
 *   和 `scripts/verify-desktop.ps1` 的真桌面验证互补；
 * - 用系统 Chrome（`channel: 'chrome'`），CI 需要 `playwright install chromium`
 *   时把 channel 去掉即可。
 */
export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: 'http://localhost:4173',
    channel: 'chrome',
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
