import { useState } from 'react'
import { Icon } from './Icon'
import { saveBotManifest } from '../studioApi'
import { useStore } from '../store'
import type { Bot, BotManifest } from '../types'

function initialText(bot: Bot) {
  if (bot.manifest) return JSON.stringify(bot.manifest, null, 2)
  return JSON.stringify({
    schemaVersion: 'botdeck/v1',
    id: bot.id,
    name: bot.name,
    capabilities: [],
    plugins: [],
  }, null, 2)
}

export function BotManifestModal({ bot, onClose }: { bot: Bot; onClose: () => void }) {
  const notify = useStore((s) => s.notify)
  const refresh = useStore((s) => s.refresh)
  const [text, setText] = useState(() => initialText(bot))
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)

  async function submit() {
    setError('')
    let parsed: unknown
    try {
      parsed = JSON.parse(text)
    } catch (err) {
      setError(err instanceof Error ? `JSON 格式错误：${err.message}` : 'JSON 格式错误')
      return
    }
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
      setError('manifest 必须是一个 JSON 对象')
      return
    }
    setSaving(true)
    try {
      const res = await saveBotManifest(bot.id, parsed as BotManifest)
      if (res.errors.length) notify(`Bot manifest 已保存，但能力绑定未就绪：${res.errors.join('；')}`)
      else notify(`Bot manifest 已保存 · ${bot.id}`)
      await refresh()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : '保存 manifest 失败')
    } finally {
      setSaving(false)
    }
  }

  return (
    <div className="modal-mask" role="presentation" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="modal card modal--wide" role="dialog" aria-modal="true" aria-label={`编辑 ${bot.id} 的 Bot manifest`}>
        <div className="modal-head">
          <div>
            <div className="modal-title">配置 Bot manifest · {bot.id}</div>
            <div className="modal-sub">声明这个 Bot 可以使用哪些能力；插件安装后仍要在 plugins 和 capabilities 里绑定，才会进入能力解析。</div>
          </div>
          <button className="icon-btn" onClick={onClose} aria-label="关闭">
            <Icon name="x" size={14} />
          </button>
        </div>
        <div className="modal-body">
          <textarea
            className="plugin-json-editor"
            aria-label="Bot manifest JSON"
            spellCheck={false}
            value={text}
            onChange={(e) => setText(e.target.value)}
            rows={16}
          />
          <div className="form-note">
            `plugins[].version` 要与实际安装版本一致；只想停用插件时用插件卡右侧开关，不要把 `enabled` 改成 false。
          </div>
          {error && <div className="form-error">{error}</div>}
        </div>
        <div className="modal-foot">
          <span className="modal-note">保存后会立即写入 runtime/bots.json，并重新解析当前 Bot 的插件绑定。</span>
          <button className="btn" onClick={onClose} disabled={saving}>取消</button>
          <button className="btn btn--primary" onClick={() => void submit()} disabled={saving}>
            {saving ? '保存中…' : '保存 manifest'}
          </button>
        </div>
      </div>
    </div>
  )
}
