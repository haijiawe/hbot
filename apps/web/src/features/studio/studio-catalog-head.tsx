/**
 * 工坊目录页（模板库 / 角色库）共用的页头：返回、标题、数量与说明。
 */

import { BotDeckIcon } from '../../app/botdeck-icons'

export function StudioCatalogHead({
  eyebrow,
  icon,
  title,
  detail,
  count,
  backLabel = '返回工坊总览',
  onBack,
}: {
  eyebrow: string
  icon: Parameters<typeof BotDeckIcon>[0]['name']
  title: string
  detail: string
  count: string
  backLabel?: string
  onBack: () => void
}) {
  return (
    <header className="bd-catalog-head">
      <div>
        <span className="bd-eyebrow">
          <BotDeckIcon name={icon} size={13} />
          {eyebrow}
        </span>
        <h1>{title}</h1>
        <p>{detail}</p>
      </div>
      <div className="bd-catalog-head__side">
        <span className="bd-chip bd-chip--ok">{count}</span>
        <button type="button" className="bd-btn" onClick={onBack}>
          <BotDeckIcon name="chevron" size={12} />
          {backLabel}
        </button>
      </div>
    </header>
  )
}
