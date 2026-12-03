/**
 * 行内错误原语：统一 `role="alert"`，避免每个 feature 各写一种报错节点。
 */

import type { ReactNode } from 'react'

export function InlineError({ children }: { children: ReactNode }) {
  return (
    <p className="inline-error" role="alert">
      {children}
    </p>
  )
}
