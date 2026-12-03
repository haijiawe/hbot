/**
 * 当前 Bot 的功能包默认层（`bot_feature_defaults` / `bot_feature_default_set` /
 * `bot_feature_default_reset`）。
 *
 * 这层跨会话共享：会话没有自己的覆盖行时，就用这里的开关与配置；这里也没有行时，
 * 才回落到项目清单的 `defaultEnabled`。它不改清单、不影响其他 Bot。
 */

import { useCallback, useEffect, useState } from 'react'
import { errorMessage } from '../../lib/format'
import type { FeatureDefaultView } from '../../lib/ipc'
import {
  listBotFeatureDefaults,
  resetBotFeatureDefault,
  setBotFeatureDefault,
} from '../../lib/hub-api'
import { parseFeatureConfig } from './feature-config'
import '../../styles/features.css'

function FeatureDefaultRow({
  feature,
  disabled,
  onToggle,
  onSaveConfig,
  onReset,
}: {
  feature: FeatureDefaultView
  disabled: boolean
  onToggle: (next: boolean) => void
  onSaveConfig: (config: Record<string, unknown>) => Promise<void>
  onReset: () => void
}) {
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState(() => JSON.stringify(feature.config, null, 2))
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)

  useEffect(() => {
    if (!editing) setDraft(JSON.stringify(feature.config, null, 2))
  }, [feature.config, editing])

  async function save(): Promise<void> {
    setError(null)
    let config: Record<string, unknown>
    try {
      config = parseFeatureConfig(draft)
    } catch (cause) {
      setError(errorMessage(cause))
      return
    }
    setSaving(true)
    try {
      await onSaveConfig(config)
      setEditing(false)
    } catch (cause) {
      setError(errorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  const changed = feature.updatedAt !== null
  const busy = disabled || saving

  return (
    <li className="wb-feature">
      <div className="wb-feature__head">
        <div className="wb-feature__title">
          <b>{feature.name}</b>
          <code>{feature.id}</code>
          {changed ? (
            <span className="wb-feature__changed">Bot 默认</span>
          ) : (
            <span className="wb-tag">跟随清单</span>
          )}
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={feature.enabled}
          aria-label={`${feature.enabled ? '关闭' : '开启'} ${feature.name} 的 Bot 默认`}
          className={'wb-switch' + (feature.enabled ? ' wb-switch--on' : '')}
          disabled={busy}
          onClick={() => onToggle(!feature.enabled)}
        >
          <span className="wb-switch__dot" />
          {feature.enabled ? '已启用' : '已停用'}
        </button>
      </div>
      <p className="wb-feature__description">{feature.description || '（没有说明）'}</p>
      <div className="wb-feature__meta">
        {feature.commands.length > 0 ? (
          <span>
            命令：
            {feature.commands.map((command) => (
              <code key={command}>/{command}</code>
            ))}
          </span>
        ) : (
          <span>无命令，只在消息钩子里生效</span>
        )}
        {feature.capabilities.length > 0 ? (
          <span>
            能力：
            {feature.capabilities.map((capability) => (
              <code key={capability}>{capability}</code>
            ))}
          </span>
        ) : null}
      </div>

      {editing ? (
        <div className="wb-feature__config">
          <label>
            Bot 默认配置（JSON 对象，整体覆盖）
            <textarea
              aria-label={`${feature.name} 的 Bot 默认配置 JSON`}
              value={draft}
              onChange={(event) => setDraft(event.target.value)}
              spellCheck={false}
              rows={6}
            />
          </label>
          {error !== null ? (
            <p className="wb-error" role="alert">
              {error}
            </p>
          ) : null}
          <div className="wb-actions">
            <button type="button" className="wb-btn" onClick={() => void save()} disabled={busy}>
              {saving ? '保存中…' : '保存配置'}
            </button>
            <button
              type="button"
              className="wb-btn"
              onClick={() => {
                setEditing(false)
                setError(null)
                setDraft(JSON.stringify(feature.config, null, 2))
              }}
              disabled={busy}
            >
              取消
            </button>
          </div>
        </div>
      ) : (
        <div className="wb-feature__config-summary">
          <code>{JSON.stringify(feature.config)}</code>
          <button type="button" className="wb-btn" onClick={() => setEditing(true)} disabled={busy}>
            改配置
          </button>
          {changed ? (
            <button type="button" className="wb-btn wb-btn--sm" onClick={onReset} disabled={busy}>
              恢复清单默认
            </button>
          ) : null}
        </div>
      )}
    </li>
  )
}

export function BotFeatureDefaults({
  botId,
  refreshToken = 0,
}: {
  botId: string
  refreshToken?: number
}) {
  const [items, setItems] = useState<FeatureDefaultView[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [savingId, setSavingId] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [onlyChanged, setOnlyChanged] = useState(false)
  const [showInherited, setShowInherited] = useState(false)

  const load = useCallback(async () => {
    if (botId === '') {
      setItems([])
      setLoading(false)
      return
    }
    setLoading(true)
    try {
      setItems(await listBotFeatureDefaults(botId))
      setError(null)
    } catch (cause) {
      setError('读取 Bot 默认失败：' + errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }, [botId])

  useEffect(() => {
    void load()
  }, [load, refreshToken])

  const normalized = query.trim().toLowerCase()
  const changedCount = items.filter((feature) => feature.updatedAt !== null).length

  // 有搜索词时自动展开“跟随清单”，否则改过默认后 88 条继承项会一直占着首屏。
  useEffect(() => {
    if (normalized.length > 0) setShowInherited(true)
  }, [normalized])

  useEffect(() => {
    if (changedCount === 0) setShowInherited(true)
  }, [changedCount])

  async function setDefault(
    featureId: string,
    enabled: boolean,
    config: Record<string, unknown> | null,
  ): Promise<void> {
    setSavingId(featureId)
    setError(null)
    try {
      setItems(await setBotFeatureDefault(botId, featureId, enabled, config))
    } catch (cause) {
      setError('保存 Bot 默认失败：' + errorMessage(cause))
      throw cause
    } finally {
      setSavingId(null)
    }
  }

  async function resetDefault(featureId: string): Promise<void> {
    setSavingId(featureId)
    setError(null)
    try {
      setItems(await resetBotFeatureDefault(botId, featureId))
    } catch (cause) {
      setError('恢复清单默认失败：' + errorMessage(cause))
    } finally {
      setSavingId(null)
    }
  }

  if (botId === '') {
    return <p className="wb-empty">当前项目还没有可用的 Bot，无法编辑 Bot 默认。</p>
  }

  if (loading) {
    return (
      <p className="wb-empty" role="status">
        正在读取 Bot 默认…
      </p>
    )
  }

  const filtered = items.filter((feature) => {
    if (onlyChanged && feature.updatedAt === null) return false
    if (normalized.length === 0) return true
    return [
      feature.id,
      feature.name,
      feature.description,
      ...feature.commands,
      ...feature.capabilities,
    ]
      .join(' ')
      .toLowerCase()
      .includes(normalized)
  })
  const changedFeatures = filtered.filter((feature) => feature.updatedAt !== null)
  const inheritedFeatures = filtered.filter((feature) => feature.updatedAt === null)

  function renderRow(feature: FeatureDefaultView) {
    return (
      <FeatureDefaultRow
        key={feature.id}
        feature={feature}
        disabled={savingId !== null}
        onToggle={(next) => {
          void setDefault(feature.id, next, null).catch(() => {
            // 错误已经写进面板；这里只阻止未处理的 rejection。
          })
        }}
        onSaveConfig={(config) => setDefault(feature.id, feature.enabled, config)}
        onReset={() => void resetDefault(feature.id)}
      />
    )
  }

  return (
    <section className="wb-card" aria-label="Bot 功能包默认">
      <div className="wb-card__title">Bot 默认（当前 Bot 共享）</div>
      <p className="wb-note">
        这里改的是当前 Bot 的默认开关与配置，所有会话在没有本会话覆盖时都用它；
        不改项目清单，也不影响其他 Bot。清单兜底值看「项目功能包」。
      </p>
      {error !== null ? (
        <p className="wb-error" role="alert">
          {error}{' '}
          <button type="button" className="wb-btn" onClick={() => void load()}>
            重试
          </button>
        </p>
      ) : null}
      {items.length === 0 ? (
        <p className="wb-empty">
          这个项目还没有功能包。在 <code>src/features/&lt;id&gt;/feature.json</code> 写一份清单，
          再在 <code>index.ts</code> 里实现玩法。
        </p>
      ) : (
        <>
          <div className="wb-catalog__search">
            <input
              className="wb-input"
              type="search"
              aria-label="搜索 Bot 默认"
              placeholder="搜索名称、id、命令或能力"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
            />
            <label className="wb-check">
              <input
                type="checkbox"
                checked={onlyChanged}
                onChange={(event) => setOnlyChanged(event.target.checked)}
              />
              只看已改默认
            </label>
            <span className="wb-cap__detail">
              {filtered.length} / {items.length} 个 · 已改默认 {changedCount} 个
            </span>
          </div>
          {filtered.length === 0 ? (
            <p className="wb-empty">没有匹配的功能包。</p>
          ) : (
            <div className="wb-feature-groups">
              {changedFeatures.length > 0 ? (
                <section className="wb-feature-group" aria-label="已改默认">
                  <div className="wb-feature-group__title">
                    已改默认 <b>{changedFeatures.length}</b>
                  </div>
                  <ul className="wb-feature-list">{changedFeatures.map(renderRow)}</ul>
                </section>
              ) : null}
              {inheritedFeatures.length > 0 ? (
                <details
                  className="wb-feature-group"
                  open={showInherited}
                  onToggle={(event) => setShowInherited(event.currentTarget.open)}
                >
                  <summary className="wb-feature-group__title">
                    跟随清单默认 <b>{inheritedFeatures.length}</b>
                  </summary>
                  <p className="wb-note">
                    这些包还没有 Bot 默认覆盖。点开关或保存配置，就会在 Bot 默认层创建一条覆盖。
                  </p>
                  <ul className="wb-feature-list">{inheritedFeatures.map(renderRow)}</ul>
                </details>
              ) : null}
            </div>
          )}
        </>
      )}
    </section>
  )
}
