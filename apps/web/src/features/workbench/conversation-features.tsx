/**
 * 一个会话的功能包开关与配置（`bot_features` / `bot_feature_set`）。
 *
 * 功能包是项目里的 `src/features/<id>/`，不是宿主插件；这个面板只改**本会话**的
 * 覆盖行。没有覆盖时先跟随当前 Bot 默认（`bot_feature_defaults`），Bot 也没改过
 * 才回落到清单的 `defaultEnabled`。`updatedAt === null` 就是“本会话没改过”。
 *
 * 配置是原样 JSON 对象，宿主不解释字段；保存前只做“必须是对象”的校验，与后端
 * `bot_feature_set` 的拒绝条件一致。解析失败不发命令，错误留在本地。
 */

import { useCallback, useEffect, useState } from 'react'
import { errorMessage } from '../../lib/format'
import type { FeatureView } from '../../lib/ipc'
import { dispatch } from '../../lib/ipc'
import { parseFeatureConfig } from './feature-config'

function FeatureRow({
  feature,
  disabled,
  onToggle,
  onSaveConfig,
  onReset,
}: {
  feature: FeatureView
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
          {changed ? <span className="wb-feature__changed">本会话覆盖</span> : null}
        </div>
        <button
          type="button"
          role="switch"
          aria-checked={feature.enabled}
          aria-label={`${feature.enabled ? '关闭' : '开启'} ${feature.name}`}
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
            本会话配置（JSON 对象，整体覆盖）
            <textarea
              aria-label={`${feature.name} 的配置 JSON`}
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
              恢复默认
            </button>
          ) : null}
        </div>
      )}
    </li>
  )
}

function InheritedFeatureRow({
  feature,
  layer,
  disabled,
  onOverride,
}: {
  feature: FeatureView
  layer: 'bot' | 'manifest'
  disabled: boolean
  onOverride: () => void
}) {
  const enabled = layer === 'bot' ? feature.enabled : feature.defaultEnabled
  return (
    <li className="wb-feature wb-feature--inherited">
      <div className="wb-feature__head">
        <div className="wb-feature__title">
          <b>{feature.name}</b>
          <code>{feature.id}</code>
          <span className={enabled ? 'wb-tag wb-tag--on' : 'wb-tag'}>
            {layer === 'bot'
              ? `跟随 Bot 默认 · ${enabled ? '已启用' : '已停用'}`
              : `跟随清单默认 · ${enabled ? '默认启用' : '默认停用'}`}
          </span>
        </div>
        <button type="button" className="wb-btn wb-btn--sm" onClick={onOverride} disabled={disabled}>
          改为覆盖
        </button>
      </div>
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
      </div>
    </li>
  )
}

export function ConversationFeatures({
  botId,
  conversationId,
}: {
  botId: string
  conversationId: string
}) {
  const [items, setItems] = useState<FeatureView[]>([])
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [savingId, setSavingId] = useState<string | null>(null)

  const load = useCallback(async () => {
    setLoading(true)
    try {
      const rows = await dispatch({ type: 'bot_features', botId, conversationId })
      setItems(rows)
      setError(null)
    } catch (cause) {
      setError('读取功能包失败：' + errorMessage(cause))
    } finally {
      setLoading(false)
    }
  }, [botId, conversationId])

  useEffect(() => {
    void load()
  }, [load])

  async function setFeature(
    featureId: string,
    enabled: boolean,
    config: Record<string, unknown> | null,
  ): Promise<void> {
    setSavingId(featureId)
    setError(null)
    try {
      const rows = await dispatch({
        type: 'bot_feature_set',
        botId,
        conversationId,
        featureId,
        enabled,
        config,
      })
      setItems(rows)
    } catch (cause) {
      setError('保存功能包失败：' + errorMessage(cause))
      throw cause
    } finally {
      setSavingId(null)
    }
  }

  async function resetFeature(featureId: string): Promise<void> {
    setSavingId(featureId)
    setError(null)
    try {
      const rows = await dispatch({
        type: 'bot_feature_reset',
        botId,
        conversationId,
        featureId,
      })
      setItems(rows)
    } catch (cause) {
      setError('恢复默认失败：' + errorMessage(cause))
    } finally {
      setSavingId(null)
    }
  }

  if (loading) {
    return (
      <p className="wb-empty" role="status">
        正在读取功能包…
      </p>
    )
  }

  const overridden = items.filter((feature) => feature.updatedAt !== null)
  const inherited = items.filter((feature) => feature.updatedAt === null)
  const botInherited = inherited.filter((feature) => feature.botUpdatedAt !== null)
  const manifestInherited = inherited.filter((feature) => feature.botUpdatedAt === null)

  return (
    <div className="wb-features">
      <p className="wb-note">
        这里只保存<strong>本会话覆盖</strong>；没有覆盖时先跟随当前 Bot 默认，Bot 也没改过才用项目清单默认。
        Bot 默认在「能力 → Bot 默认」里改，项目里有哪些功能包看「能力 → 项目功能包」。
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
          再在 <code>index.ts</code> 里实现玩法；模板见 <code>community</code> 的项目模板。
        </p>
      ) : (
        <>
          {overridden.length === 0 ? (
            <p className="wb-empty">
              本会话没有覆盖；{botInherited.length} 个跟随 Bot 默认，{manifestInherited.length}{' '}
              个跟随清单默认。
            </p>
          ) : (
            <>
              <div className="wb-card__title">本会话覆盖（{overridden.length} 个）</div>
              <ul className="wb-feature-list">
                {overridden.map((feature) => (
                  <FeatureRow
                    key={feature.id}
                    feature={feature}
                    disabled={savingId !== null}
                    onToggle={(next) => {
                      void setFeature(feature.id, next, null).catch(() => {
                        // 错误已经写进面板；这里只阻止未处理的 rejection。
                      })
                    }}
                    onSaveConfig={(config) => setFeature(feature.id, feature.enabled, config)}
                    onReset={() => void resetFeature(feature.id)}
                  />
                ))}
              </ul>
            </>
          )}
          {botInherited.length > 0 ? (
            <details className="wb-feature__inherited">
              <summary>跟随 Bot 默认（{botInherited.length} 个）</summary>
              <ul className="wb-feature-list">
                {botInherited.map((feature) => (
                  <InheritedFeatureRow
                    key={feature.id}
                    feature={feature}
                    layer="bot"
                    disabled={savingId !== null}
                    onOverride={() => {
                      void setFeature(feature.id, feature.enabled, null).catch(() => {
                        // 同 FeatureRow：错误已进面板。
                      })
                    }}
                  />
                ))}
              </ul>
            </details>
          ) : null}
          {manifestInherited.length > 0 ? (
            <details className="wb-feature__inherited">
              <summary>跟随清单默认（{manifestInherited.length} 个）</summary>
              <ul className="wb-feature-list">
                {manifestInherited.map((feature) => (
                  <InheritedFeatureRow
                    key={feature.id}
                    feature={feature}
                    layer="manifest"
                    disabled={savingId !== null}
                    onOverride={() => {
                      void setFeature(feature.id, feature.enabled, null).catch(() => {
                        // 同 FeatureRow：错误已进面板。
                      })
                    }}
                  />
                ))}
              </ul>
            </details>
          ) : null}
        </>
      )}
    </div>
  )
}
