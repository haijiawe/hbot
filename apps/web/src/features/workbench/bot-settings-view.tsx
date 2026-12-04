/**
 * 工坊「Bot 本体」面：一个项目一个 Bot 的唯一配置入口。
 *
 * 旧实例列表退场后，模型 / 密钥 / 人设 / 知识源 / 工具策略不能跟着消失；
 * 这里复用详情页的 `BotConfig`，但隐藏重复的渠道连接区，连接仍由「渠道」面负责。
 * 该模块被 `studio-pages` 懒加载，避免把整份 Bot 详情带进首屏预算。
 */

import { useEffect, useState, type ReactNode } from 'react'
import type { BotProfileView } from '../../lib/ipc'
import { errorMessage } from '../../lib/format'
import { getBotProfile } from '../../lib/hub-api'
import { useRunStore } from '../../stores/run-store'
import { BotConfig } from '../hub/bot-detail'
import { BoundaryNote } from './boundary-note'

export default function BotSettingsView({ onOpenCode }: { onOpenCode?: (path?: string) => void }) {
  const bots = useRunStore((state) => state.bots)
  const selectedId = useRunStore((state) => state.botId)
  const bot = bots.find((item) => item.botId === selectedId) ?? bots[0] ?? null
  const botId = bot?.botId ?? null
  const [profile, setProfile] = useState<BotProfileView | null>(null)
  const [error, setError] = useState<string | null>(null)

  // 只跟 botId：保存后的 refresh 会换掉 bots 数组里的对象，不能让表单
  // 因此卸载重读，否则成功提示和未保存输入都会被重置。
  useEffect(() => {
    let active = true
    setProfile(null)
    setError(null)
    if (botId === null) return () => undefined
    void getBotProfile(botId)
      .then((view) => {
        if (active) setProfile(view)
      })
      .catch((cause: unknown) => {
        if (active) setError('读取 Bot 本体失败：' + errorMessage(cause))
      })
    return () => {
      active = false
    }
  }, [botId])

  let content: ReactNode
  if (bot === null) {
    content = (
      <section className="bd-card bd-card--center">
        <h2>这个项目还没有 Bot</h2>
        <p className="bd-note">先在项目根目录的 bots.json 登记一个 Bot，Bot 本体面才有可编辑对象。</p>
      </section>
    )
  } else if (error !== null) {
    content = (
      <section className="bd-card bd-card--center">
        <p className="inline-error">{error}</p>
      </section>
    )
  } else if (profile === null) {
    content = (
      <section className="bd-card bd-card--center">
        <p className="bd-note">正在读取 {bot.name} 的设置…</p>
      </section>
    )
  } else {
    content = <BotConfig profile={profile} onSaved={setProfile} onOpenCode={onOpenCode} embedded />
  }

  return (
    <div className="wb-surface-stack">
      <BoundaryNote active="bot" />
      {content}
    </div>
  )
}
