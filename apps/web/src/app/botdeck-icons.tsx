/**
 * BotDeck 单壳的图标集。
 *
 * 单壳需要一套轻量的线性图标；旧 activity-bar 的内联 SVG 是按 36×34 的 IDE 尺度画的，
 * 直接放大到 236px 侧栏会显得脏。这里只做“形状”一件事，尺寸/颜色由 CSS 与 currentColor 决定。
 */

export type BotDeckIconName =
  | 'home'
  | 'bot'
  | 'alert'
  | 'logs'
  | 'plug'
  | 'spark'
  | 'users'
  | 'settings'
  | 'board'
  | 'docs'
  | 'grid'
  | 'template'
  | 'layers'
  | 'project'
  | 'plus'
  | 'code'
  | 'file'
  | 'search'
  | 'bug'
  | 'device'
  | 'replay'
  | 'play'
  | 'chevron'
  | 'arrow'
  | 'moon'
  | 'sun'
  | 'panel'
  | 'folder'
  | 'check'
  | 'x'
  | 'shield'
  | 'menu'
  | 'edit'
  | 'copy'

interface IconPath {
  d: string
  /** 需要额外一段路径时使用（例如 play 的三角形）。 */
  extra?: string
}

const PATHS: Record<BotDeckIconName, IconPath> = {
  home: { d: 'M3 10.5 12 3l9 7.5M5 9.5V21h14V9.5' },
  bot: { d: 'M7 8h10a2 2 0 0 1 2 2v8H5v-8a2 2 0 0 1 2-2Zm5-5v5M8 14h.01M16 14h.01M4 12H2m20 0h-2' },
  alert: { d: 'M12 3 2.5 20h19L12 3Zm0 6v5m0 4h.01' },
  logs: { d: 'M4 5h16v14H4V5Zm3 4h10M7 12h6M7 15h8' },
  plug: { d: 'M8 3v5m8-5v5M6 8h12v5a6 6 0 0 1-12 0V8Zm6 11v2' },
  spark: { d: 'M12 3v4m0 10v4M3 12h4m10 0h4M6 6l2.5 2.5m7 7L18 18M18 6l-2.5 2.5m-7 7L6 18' },
  users: { d: 'M8 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6Zm-6 9c0-3 2.5-5 6-5s6 2 6 5M17 5.5a2.5 2.5 0 0 1 0 5M18 15c2 .2 4 1.8 4 5' },
  settings: { d: 'M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Zm0-11v2m0 11v2M4.5 7.5l1.8 1m11.4 7l1.8 1M4.5 16.5l1.8-1m11.4-7l1.8-1' },
  board: { d: 'M4 4h16v16H4V4Zm0 5h16M9 9v11M4 14h5' },
  docs: { d: 'M6 3h8l4 4v14H6V3Zm8 0v5h5M9 12h6M9 16h4' },
  grid: { d: 'M4 4h6v6H4V4Zm10 0h6v6h-6V4ZM4 14h6v6H4v-6Zm10 0h6v6h-6v-6Z' },
  template: { d: 'M4 4h16v16H4V4Zm0 5h16M8 9v11' },
  layers: { d: 'M12 3 3 8l9 5 9-5-9-5ZM3 12l9 5 9-5M3 16l9 5 9-5' },
  project: { d: 'M3 6h7l2 2h9v11H3V6Z' },
  plus: { d: 'M12 5v14M5 12h14' },
  code: { d: 'm8 8-4 4 4 4m8-8 4 4-4 4M14 5l-4 14' },
  file: { d: 'M6 3h8l4 4v14H6V3Zm8 0v5h5' },
  search: { d: 'M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13Zm5-1 5 5' },
  bug: { d: 'M8 8a4 4 0 0 1 8 0v6a4 4 0 0 1-8 0V8Zm-3 4h3m10 0h3M6 7l2 1m10-1-2 1M6 17l2-1m10 1-2-1' },
  device: { d: 'M4 5h16v10H4V5Zm5 14h6M12 15v4' },
  replay: { d: 'M4 12a8 8 0 1 0 2.3-5.7M4 4v4h4M9 12v-2l3 2-3 2v-2' },
  play: { d: 'M8 5v14l10-7-10-7Z' },
  chevron: { d: 'm9 6 6 6-6 6' },
  arrow: { d: 'M5 12h14m-5-5 5 5-5 5' },
  moon: { d: 'M19 14.5A7.5 7.5 0 0 1 9.5 5a7.5 7.5 0 1 0 9.5 9.5Z' },
  sun: { d: 'M12 4v2m0 12v2M4 12h2m12 0h2M6.3 6.3l1.4 1.4m8.6 8.6 1.4 1.4M6.3 17.7l1.4-1.4m8.6-8.6 1.4-1.4M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z' },
  panel: { d: 'M3 4h18v16H3V4Zm12 0v16' },
  folder: { d: 'M3 6h7l2 2h9v11H3V6Z' },
  check: { d: 'm5 12 4 4 10-10' },
  x: { d: 'M6 6l12 12M18 6 6 18' },
  shield: { d: 'M12 3 4 6v6c0 4.5 3.4 7.5 8 9 4.6-1.5 8-4.5 8-9V6l-8-3Z' },
  menu: { d: 'M4 7h16M4 12h16M4 17h16' },
  edit: { d: 'M4 20h4L19 9l-4-4L4 16v4Zm10-15 4 4' },
  copy: { d: 'M8 8h12v12H8V8Zm-4 8H2V2h14v2' },
}

export interface BotDeckIconProps {
  name: BotDeckIconName
  size?: number
  className?: string
}

export function BotDeckIcon({ name, size = 16, className }: BotDeckIconProps) {
  const path = PATHS[name]
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.6}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d={path.d} />
      {path.extra ? <path d={path.extra} /> : null}
    </svg>
  )
}

