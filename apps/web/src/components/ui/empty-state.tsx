/**
 * 空状态原语：一个图标、一个标题、一段说明和可选的下一步。
 *
 * 视觉仍由调用方给 `className`（例如聊天卡片有自己的 `bd-chat-empty`），
 * 结构统一后新增页面不必再各写一套“图标 + h3 + p”。
 */

import type { ReactNode } from 'react'

export function EmptyState({
  className = '',
  icon,
  title,
  children,
  actions,
}: {
  className?: string
  icon?: ReactNode
  title: string
  children?: ReactNode
  actions?: ReactNode
}) {
  return (
    <div className={['bd-empty', className].filter(Boolean).join(' ')}>
      {icon !== undefined ? icon : null}
      <h3>{title}</h3>
      {children !== undefined ? <p>{children}</p> : null}
      {actions !== undefined ? <div className="bd-empty__actions">{actions}</div> : null}
    </div>
  )
}
