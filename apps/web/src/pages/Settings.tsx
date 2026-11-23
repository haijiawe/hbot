import { useState } from 'react'
import { Icon } from '../components/Icon'
import { useStore } from '../store'

const defaults = {
  name: '主集群 · 生产',
  policy: 'unless-stopped',
  heartbeat: '30',
  retention: '14 天 / 20MB',
  publicAccess: false,
  autoRestart: true,
  token: 'napcat-webui-demo-token',
  modelKey: 'sk-botdeck-demo',
  source: 'env',
}

type Form = typeof defaults

export function Settings() {
  const notify = useStore((s) => s.notify)
  const [form, setForm] = useState<Form>(defaults)
  const [baseline, setBaseline] = useState<Form>(defaults)
  const [reveal, setReveal] = useState<'' | 'token' | 'model'>('')
  const [error, setError] = useState('')
  const dirty = JSON.stringify(form) !== JSON.stringify(baseline)

  const patch = <K extends keyof Form>(key: K, value: Form[K]) => {
    setForm((f) => ({ ...f, [key]: value }))
    setError('')
  }

  const save = () => {
    const heartbeat = Number(form.heartbeat)
    if (!form.name.trim()) return setError('集群名称不能为空。')
    if (!Number.isFinite(heartbeat) || heartbeat < 5 || heartbeat > 120) return setError('心跳间隔需要在 5–120 秒之间。')
    setBaseline(form)
    setError('')
    notify('设置已保存，对新建实例生效')
  }

  const reset = () => {
    setForm(defaults)
    setError('')
    notify('已恢复默认值，尚未保存')
  }

  return (
    <div className="content-inner">
      <div className="settings">
        <div className="form-card card">
          <h3>集群</h3>
          <div className="field">
            <label htmlFor="cluster-name">集群名称</label>
            <input id="cluster-name" value={form.name} onChange={(e) => patch('name', e.target.value)} />
          </div>
          <div className="field">
            <label htmlFor="restart-policy">默认重启策略</label>
            <select id="restart-policy" value={form.policy} onChange={(e) => patch('policy', e.target.value)}>
              <option value="unless-stopped">除非手动停止（推荐）</option>
              <option value="always">总是重启</option>
              <option value="on-failure">失败时重启</option>
            </select>
          </div>
          <div className="field">
            <label htmlFor="heartbeat">心跳间隔（秒）</label>
            <input id="heartbeat" inputMode="numeric" value={form.heartbeat} onChange={(e) => patch('heartbeat', e.target.value)} />
            <span className="field-hint">建议 15–60 秒；过短会增加探活开销。</span>
          </div>
          <div className="field">
            <label htmlFor="retention">日志保留</label>
            <select id="retention" value={form.retention} onChange={(e) => patch('retention', e.target.value)}>
              <option>7 天 / 20MB</option>
              <option>14 天 / 20MB</option>
              <option>30 天 / 50MB</option>
            </select>
          </div>
          <div className="form-note">修改后对所有新建实例生效；已存在实例需在实例页单独保存并重启。</div>
        </div>

        <div className="form-card card">
          <h3>凭据与安全</h3>
          <div className="field">
            <label htmlFor="napcat-token">NapCat WebUI Token（qq-01）</label>
            <div className="input-with-action">
              <input
                id="napcat-token"
                type={reveal === 'token' ? 'text' : 'password'}
                value={form.token}
                onChange={(e) => patch('token', e.target.value)}
                autoComplete="off"
              />
              <button
                className="icon-btn"
                type="button"
                aria-label={reveal === 'token' ? '隐藏 Token' : '显示 Token'}
                onClick={() => setReveal(reveal === 'token' ? '' : 'token')}
              >
                <Icon name={reveal === 'token' ? 'eyeOff' : 'eye'} size={14} />
              </button>
            </div>
          </div>
          <div className="field">
            <label htmlFor="model-key">模型 API Key</label>
            <div className="input-with-action">
              <input
                id="model-key"
                type={reveal === 'model' ? 'text' : 'password'}
                value={form.modelKey}
                onChange={(e) => patch('modelKey', e.target.value)}
                autoComplete="off"
              />
              <button
                className="icon-btn"
                type="button"
                aria-label={reveal === 'model' ? '隐藏模型 Key' : '显示模型 Key'}
                onClick={() => setReveal(reveal === 'model' ? '' : 'model')}
              >
                <Icon name={reveal === 'model' ? 'eyeOff' : 'eye'} size={14} />
              </button>
            </div>
          </div>
          <div className="field">
            <label htmlFor="credential-source">凭据来源</label>
            <select id="credential-source" value={form.source} onChange={(e) => patch('source', e.target.value)}>
              <option value="env">环境变量（.env.qq01）</option>
              <option value="vault">密钥管理服务</option>
            </select>
            <span className="field-hint">凭据只在运行层读取，不写进前端包。</span>
          </div>

          <div className="toggle-row">
            <p>
              面板公网访问
              <span>建议只开 443 + 基础认证，WebUI 端口不对公网暴露</span>
            </p>
            <button
              type="button"
              className="switch"
              data-on={form.publicAccess}
              role="switch"
              aria-checked={form.publicAccess}
              aria-label="面板公网访问"
              onClick={() => patch('publicAccess', !form.publicAccess)}
            />
          </div>
          <div className="toggle-row">
            <p>
              错误自动拉起
              <span>连续 2 次健康检查失败触发重启</span>
            </p>
            <button
              type="button"
              className="switch"
              data-on={form.autoRestart}
              role="switch"
              aria-checked={form.autoRestart}
              aria-label="错误自动拉起"
              onClick={() => patch('autoRestart', !form.autoRestart)}
            />
          </div>
          {form.publicAccess && <div className="form-note">公网访问已开启；保存前请确认域名、证书和访问白名单。</div>}
          <button className="btn" type="button" onClick={() => notify('凭据测试通过（演示，不会输出明文）')}>
            <Icon name="key" size={13} />
            测试凭据
          </button>
        </div>
      </div>

      {error && <div className="form-error settings-error">{error}</div>}
      <div className="settings-bar card">
        <span className="save-state" data-dirty={dirty}>
          <span className={`dot dot--${dirty ? 'degraded' : 'online'}`} />
          {dirty ? '有未保存的更改' : '已保存'}
        </span>
        <span className="panel-sub">交接版：保存只改当前页面状态，刷新后恢复种子值。</span>
        <div className="spacer" />
        <button className="btn btn--sm" onClick={reset} disabled={!dirty}>恢复默认</button>
        <button className="btn btn--sm btn--primary" onClick={save} disabled={!dirty}>保存设置</button>
      </div>

      <div className="panel card">
        <div className="panel-head">
          <div>
            <div className="panel-title">资源水位</div>
            <div className="panel-sub">按 6 个实例估算 · 建议单机上限 8 个 QQ 实例</div>
          </div>
          <span className="chip">2 秒刷新</span>
        </div>
        <div className="platform-bars">
          {[
            { label: 'CPU', value: 46, total: '8 核' },
            { label: '内存', value: 61, total: '16 GB' },
            { label: '磁盘', value: 28, total: '240 GB' },
            { label: '带宽', value: 33, total: '20 Mbps' },
          ].map((r) => (
            <div className="platform-row" key={r.label} style={{ gridTemplateColumns: '58px minmax(0,1fr) 108px' }}>
              <span>{r.label}</span>
              <div className="bar-track">
                <div className="bar-fill" style={{ width: `${r.value}%`, background: r.value > 60 ? 'var(--warn)' : 'var(--accent)' }} />
              </div>
              <b>{r.value}% · {r.total}</b>
            </div>
          ))}
        </div>
      </div>
    </div>
  )
}
