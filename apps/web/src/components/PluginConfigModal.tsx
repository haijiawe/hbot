import { useEffect, useState } from 'react'
import { Icon } from './Icon'
import { fetchPluginConfig, fetchPluginLogs, savePluginConfig, uninstallPlugin, type PluginLog } from '../studioApi'
import { useStore } from '../store'
import type { PluginRecord } from '../types'

export function PluginConfigModal({
  botId,
  plugin,
  onClose,
  onUninstalled,
}: {
  botId: string
  plugin: PluginRecord
  onClose: () => void
  onUninstalled: () => void
}) {
  const notify = useStore((s) => s.notify)
  const refresh = useStore((s) => s.refresh)
  const [text, setText] = useState('{}')
  const [logs, setLogs] = useState<PluginLog[]>([])
  const [configError, setConfigError] = useState('')
  const [logsError, setLogsError] = useState('')
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [uninstalling, setUninstalling] = useState(false)

  useEffect(() => {
    let alive = true
    setLoading(true)
    Promise.allSettled([
      fetchPluginConfig(plugin.id, botId),
      fetchPluginLogs(plugin.id, botId, 30),
    ]).then(([configResult, logsResult]) => {
      if (!alive) return
      if (configResult.status === 'fulfilled') {
        setText(JSON.stringify(configResult.value.config || {}, null, 2))
        setConfigError('')
      } else {
        setConfigError(configResult.reason instanceof Error ? configResult.reason.message : '读取配置失败')
      }
      if (logsResult.status === 'fulfilled') {
        setLogs(logsResult.value.logs)
        setLogsError('')
      } else {
        setLogsError(logsResult.reason instanceof Error ? logsResult.reason.message : '读取插件日志失败')
      }
      setLoading(false)
    })
    return () => { alive = false }
  }, [plugin.id, botId])

  async function save() {
    setConfigError('')
    let parsed: unknown
    try {
      parsed = JSON.parse(text)
    } catch (err) {
      setConfigError(err instanceof Error ? `JSON 格式错误：${err.message}` : 'JSON 格式错误')
      return
    }
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      setConfigError('插件配置必须是一个 JSON 对象')
      return
    }
    setSaving(true)
    try {
      const res = await savePluginConfig(plugin.id, botId, parsed as Record<string, unknown>)
      notify(res.restarted ? `配置已保存并重启「${plugin.name}」worker · ${botId}` : `配置已保存 · ${plugin.name}`)
      await refresh()
      onClose()
    } catch (err) {
      setConfigError(err instanceof Error ? err.message : '保存配置失败')
    } finally {
      setSaving(false)
    }
  }

  async function uninstall() {
    if (!confirming) {
      setConfirming(true)
      return
    }
    setUninstalling(true)
    try {
      const res = await uninstallPlugin(plugin.id, botId)
      notify(res.warning
        ? `已卸载「${plugin.name}」，但 manifest 清理不完整：${res.warning}`
        : `已从 ${botId} 卸载「${plugin.name}」`)
      await refresh()
      onUninstalled()
      onClose()
    } catch (err) {
      setConfigError(err instanceof Error ? err.message : '卸载插件失败')
    } finally {
      setUninstalling(false)
    }
  }

  return (
    <div className="modal-mask" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal card modal--wide" role="dialog" aria-modal="true" aria-label={`配置 ${plugin.name}`}>
        <div className="modal-head">
          <div>
            <div className="modal-title">插件设置 · {plugin.name}</div>
            <div className="modal-sub">只作用于 {botId} · {plugin.id}@{plugin.version}</div>
          </div>
          <button className="icon-btn" onClick={onClose} aria-label="关闭">
            <Icon name="x" size={14} />
          </button>
        </div>
        <div className="modal-body">
          {loading ? <div className="panel-sub">正在读取插件配置与日志…</div> : (
            <>
              <div className="plugin-editor-label">config.json</div>
              <textarea
                className="plugin-json-editor"
                aria-label="插件配置 JSON"
                spellCheck={false}
                value={text}
                onChange={(e) => setText(e.target.value)}
                rows={10}
              />
              <div className="form-note">保存后如果插件正在运行，会重启当前 Bot 的插件 worker；不影响其他 Bot。</div>
              {configError && <div className="form-error">{configError}</div>}

              <div className="plugin-editor-label">worker 日志</div>
              {logsError ? <div className="form-error">{logsError}</div> : null}
              {!logsError && !logs.length ? <div className="modal-note">暂无 {plugin.id} 的 worker 日志；启用或试运行后会在这里出现。</div> : null}
              {logs.length > 0 && (
                <div className="plugin-log-box">
                  {logs.map((entry) => (
                    <div className="plugin-log-row" key={entry.id}>
                      <time>{entry.at}</time>
                      <span className="plugin-log-level" data-level={entry.level}>{entry.level}</span>
                      <span>{entry.text}</span>
                    </div>
                  ))}
                </div>
              )}
            </>
          )}
        </div>
        <div className="modal-foot">
          <button className="btn btn--danger btn--sm" onClick={() => void uninstall()} disabled={saving || uninstalling}>
            <Icon name="trash" size={11} />
            {uninstalling ? '卸载中…' : confirming ? '确认卸载' : '卸载插件'}
          </button>
          <span className="modal-note">
            {confirming ? '再次点击确认卸载；会删除当前 Bot 的插件目录，并从 manifest 移除声明。' : '卸载只影响当前 Bot 的安装目录与 manifest 声明。'}
          </span>
          <button className="btn" onClick={onClose} disabled={saving || uninstalling}>关闭</button>
          <button className="btn btn--primary" onClick={() => void save()} disabled={loading || saving}>
            {saving ? '保存中…' : '保存配置'}
          </button>
        </div>
      </div>
    </div>
  )
}
