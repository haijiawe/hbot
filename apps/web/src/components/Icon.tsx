import type { JSX } from 'react'

const paths: Record<string, JSX.Element> = {
  overview: (
    <>
      <rect x="3" y="3" width="7" height="7" rx="1.5" />
      <rect x="14" y="3" width="7" height="7" rx="1.5" />
      <rect x="3" y="14" width="7" height="7" rx="1.5" />
      <rect x="14" y="14" width="7" height="7" rx="1.5" />
    </>
  ),
  bot: (
    <>
      <rect x="4" y="7" width="16" height="13" rx="3" />
      <path d="M12 3v4M8.5 12v1.5M15.5 12v1.5M9 17h6" />
    </>
  ),
  projects: (
    <>
      <path d="M3 7a2 2 0 012-2h5l2 2h7a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z" />
      <path d="M3 11h18" />
    </>
  ),
  platforms: (
    <>
      <path d="M9 15l6-6M8 12l-1.5 1.5a3.5 3.5 0 105 5L13 17M16 12l1.5-1.5a3.5 3.5 0 10-5-5L11 7" />
    </>
  ),
  extensions: (
    <>
      <path d="M10 4h4v2a2 2 0 104 0h2v4h-2a2 2 0 100 4h2v4h-4v-2a2 2 0 10-4 0v2H6v-4h2a2 2 0 10-2-4H4V6h2a2 2 0 102-2z" />
    </>
  ),
  logs: (
    <>
      <path d="M4 6h16M4 12h16M4 18h10" />
    </>
  ),
  settings: (
    <>
      <path d="M4 7h10M18 7h2M4 17h4M12 17h8" />
      <circle cx="16" cy="7" r="2" />
      <circle cx="10" cy="17" r="2" />
    </>
  ),
  sun: (
    <>
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19" />
    </>
  ),
  moon: <path d="M20 14.5A8.5 8.5 0 019.5 4a8.5 8.5 0 1010.5 10.5z" />,
  search: (
    <>
      <circle cx="11" cy="11" r="6" />
      <path d="M20 20l-4-4" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  trash: (
    <>
      <path d="M4 7h16M10 7V5h4v2M6 7l1 13h10l1-13" />
      <path d="M10 11v5M14 11v5" />
    </>
  ),
  refresh: (
    <>
      <path d="M20 11a8 8 0 10-2.4 5.7" />
      <path d="M20 4v7h-7" />
    </>
  ),
  play: <path d="M8 5l11 7-11 7z" />,
  pause: <path d="M9 5v14M15 5v14" />,
  send: <path d="M4 12l16-8-5 16-4-7z" />,
  sparkle: <path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z" />,
  arrow: <path d="M7 17L17 7M9 7h8v8" />,
  chevron: <path d="M9 6l6 6-6 6" />,
  check: <path d="M5 12.5l4.5 4.5L19 7" />,
  x: <path d="M6 6l12 12M18 6L6 18" />,
  terminal: (
    <>
      <rect x="3" y="4" width="18" height="16" rx="3" />
      <path d="M7 10l2.5 2L7 14M12.5 15H17" />
    </>
  ),
  key: (
    <>
      <circle cx="8" cy="12" r="3.5" />
      <path d="M11.5 12H21M18 12v3M21 12v2" />
    </>
  ),
  bell: (
    <>
      <path d="M18 8a6 6 0 00-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M10 21h4" />
    </>
  ),
  clock: (
    <>
      <circle cx="12" cy="12" r="8" />
      <path d="M12 8v4l3 2" />
    </>
  ),
  filter: <path d="M4 5h16l-6 7v6l-4 2v-8z" />,
  code: (
    <>
      <path d="M8 6L3 12l5 6M16 6l5 6-5 6M14 4l-4 16" />
    </>
  ),
  more: (
    <>
      <circle cx="6" cy="12" r="1" />
      <circle cx="12" cy="12" r="1" />
      <circle cx="18" cy="12" r="1" />
    </>
  ),
  eye: (
    <>
      <path d="M2.5 12s3.5-6 9.5-6 9.5 6 9.5 6-3.5 6-9.5 6S2.5 12 2.5 12z" />
      <circle cx="12" cy="12" r="2.8" />
    </>
  ),
  eyeOff: (
    <>
      <path d="M3 3l18 18M10.6 6.2A10 10 0 0122 12s-1 2-3 3.4M6.2 7.1C3.9 8.8 2 12 2 12s3.5 6 10 6c1.7 0 3.2-.4 4.5-1" />
    </>
  ),
  download: (
    <>
      <path d="M12 3v11M7.5 10.5L12 15l4.5-4.5M4 19h16" />
    </>
  ),
  copy: (
    <>
      <rect x="8" y="8" width="12" height="12" rx="2" />
      <path d="M16 8V6a2 2 0 00-2-2H6a2 2 0 00-2 2v8a2 2 0 002 2h2" />
    </>
  ),
  alert: (
    <>
      <path d="M12 3l9 17H3z" />
      <path d="M12 9v4M12 16v.5" />
    </>
  ),
  server: (
    <>
      <rect x="4" y="4" width="16" height="6" rx="2" />
      <rect x="4" y="14" width="16" height="6" rx="2" />
      <path d="M8 7h.5M8 17h.5" />
    </>
  ),
  puzzle: (
    <>
      <path d="M10 4h4v2a2 2 0 104 0h2v4h-2a2 2 0 100 4h2v4h-4v-2a2 2 0 10-4 0v2H6v-4h2a2 2 0 10-2-4H4V6h2a2 2 0 102-2z" />
    </>
  ),
  close: <path d="M6 6l12 12M18 6L6 18" />,
}

export function Icon({
  name,
  className,
  size,
}: {
  name: keyof typeof paths | string
  className?: string
  size?: number
}) {
  return (
    <svg
      viewBox="0 0 24 24"
      className={`icon ${className ?? ''}`}
      style={size ? { width: size, height: size } : undefined}
      aria-hidden="true"
    >
      {paths[name] ?? paths.overview}
    </svg>
  )
}
