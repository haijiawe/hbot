/**
 * 兼容入口：旧的 `App` 名字只做一次转出，真正的单壳在 `botdeck-shell.tsx`。
 *
 * 这么做的原因：Shell 的单测与部分外部引用仍以 `App` 称呼根组件；把实现留在
 * `App.tsx` 会重新长出一套旧 IDE 外壳。这里只保留导出，不保留实现。
 */

export { BotDeckShell as App } from './botdeck-shell'
