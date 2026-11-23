import { useEffect, useState } from 'react'
import { useStore } from '../store'
import { BotProfileEditor } from './BotProfileEditor'
import { defaultBotProfile, normalizeProfileDraft, profileIssues, PLATFORM_GUIDES } from '../botProfiles'
import { platformMeta, PLATFORM_GROUP, PLATFORM_GROUP_META } from '../data'
import { fetchPlatformCatalog, type CatalogModeInfo } from '../adaptersApi'
import type { BotProfile, Platform } from '../types'

const ALL_PLATFORMS = Object.keys(platformMeta) as Platform[]

const ACCOUNT_HINTS: Record<Platform, string> = {
  qq: 'NapCat · 8812**** / AppID',
  feishu: '长连接 · AppID 73****',
  discord: 'Application ID · #8842',
  telegram: 'Bot Token · @bot',
  wechat: '企微应用 · CorpID / AgentID',
  slack: 'Bot Token · Workspace',
  dingtalk: 'Stream · AppKey',
  minecraft: '服务器地址 · 127.0.0.1:25565',
}

const STEPS = [
  { key: 'basic', label: '实例与项目', hint: '平台、账号、端口、启动方式' },
  { key: 'brain', label: '人设与能力', hint: '人设、模型、知识、工具、安全' },
  { key: 'connect', label: '平台接入', hint: '连接方式、凭据引用、事件订阅' },
] as const

const nextFreePort = (ports: number[]) => {
  const used = new Set(ports)
  for (let p = 6101; p <= 6199; p += 1) if (!used.has(p)) return p
  return 6199
}

export function CreateBotModal() {
  const open = useStore((s) => s.createOpen)
  const bots = useStore((s) => s.bots)
  const projects = useStore((s) => s.studioProjects)
  const createBot = useStore((s) => s.createBot)
  const closeCreate = useStore((s) => s.closeCreate)

  const [step, setStep] = useState(0)
  const [platform, setPlatform] = useState<Platform>('qq')
  const [name, setName] = useState('')
  const [account, setAccount] = useState('')
  const [role, setRole] = useState('')
  const [description, setDescription] = useState('')
  const [projectId, setProjectId] = useState('')
  const [groups, setGroups] = useState(0)
  const [port, setPort] = useState(6101)
  const [autoStart, setAutoStart] = useState(true)
  const [profile, setProfile] = useState<BotProfile>(() => defaultBotProfile('qq'))
  const [profileTouched, setProfileTouched] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [catalogModes, setCatalogModes] = useState<Partial<Record<Platform, CatalogModeInfo[]>>>({})

  useEffect(() => {
    if (!open) return
    setStep(0)
    setPlatform('qq')
    setName('')
    setAccount('')
    setRole('')
    setDescription('')
    setProjectId('')
    setGroups(0)
    setPort(nextFreePort(useStore.getState().bots.map((b) => b.port)))
    setAutoStart(true)
    setProfile(defaultBotProfile('qq'))
    setProfileTouched(false)
    setError(null)
    setBusy(false)
    setCatalogModes({})
    let cancelled = false
    // 平台/模式列表优先读运行层目录；读不到回退本地 PLATFORM_GUIDES 常量
    void fetchPlatformCatalog().then((catalog) => {
      if (cancelled || !catalog) return
      const map: Partial<Record<Platform, CatalogModeInfo[]>> = {}
      for (const p of catalog.platforms) map[p.id] = p.modes
      setCatalogModes(map)
    })
    return () => {
      cancelled = true
    }
  }, [open])

  if (!open) return null

  const guide = PLATFORM_GUIDES[platform]
  const selectedProject = projects.find((p) => p.id === projectId)

  const resetProfile = (nextPlatform = platform, nextName = name) => {
    const next = defaultBotProfile(nextPlatform, { name: nextName.trim() || '新 Bot', role: role.trim() })
    if (selectedProject) {
      next.capability.knowledgeBase = selectedProject.name
      next.persona.systemPrompt = `${next.persona.systemPrompt}\n当前绑定工坊项目「${selectedProject.name}」（${selectedProject.version}），回答时优先引用该项目知识库与验收口径。`
    }
    setProfile(next)
    setProfileTouched(false)
  }

  const switchPlatform = (next: Platform) => {
    setPlatform(next)
    setProfile(defaultBotProfile(next, { name: name.trim() || '新 Bot', role: role.trim() }))
  }

  const validateBasic = () => {
    if (!name.trim()) {
      setError('先给实例起个名字，比如「主号 · 社群客服」')
      return false
    }
    if (!Number.isInteger(port) || port < 6101 || port > 6199) {
      setError('端口需在 6101–6199')
      return false
    }
    if (bots.some((b) => b.port === port)) {
      setError(`端口 ${port} 已被占用，换一个`)
      return false
    }
    setError(null)
    return true
  }

  const goNext = () => {
    if (step === 0 && !validateBasic()) return
    if (step === 0 && !profileTouched) resetProfile(platform, name)
    if (step === 1) {
      // 平台凭据在下一步填，这里只校验人设/模型/知识与安全
      const issues = profileIssues(profile).filter((x) => !/AppID|密钥|连接|事件/.test(x))
      if (issues.length) {
        setError(`人设与能力还不完整：${issues.join('、')}`)
        return
      }
      setError(null)
    }
    setStep((s) => Math.min(STEPS.length - 1, s + 1))
  }

  const submit = async () => {
    if (!validateBasic()) {
      setStep(0)
      return
    }
    const issues = profileIssues(profile)
    if (issues.length) {
      setError(`平台接入还不完整：${issues.join('、')}`)
      return
    }
    setError(null)
    setBusy(true)
    const finalProfile = normalizeProfileDraft(profile, platform, { name: name.trim(), role: role.trim() })
    const res = await createBot({
      name: name.trim(),
      platform,
      account: account.trim(),
      role: role.trim() || finalProfile.persona.role,
      description: description.trim(),
      tags: finalProfile.persona.tags,
      projectId: projectId || undefined,
      projectVersion: selectedProject?.version,
      groups: Math.max(0, Math.min(999, Math.round(groups))),
      port,
      autoStart,
      profile: finalProfile,
    })
    setBusy(false)
    if (!res.ok) setError(res.error || '创建失败')
  }

  return (
    <div className="modal-mask" onClick={closeCreate}>
      <div className="modal modal--wide card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-head">
          <div>
            <div className="modal-title">接入一个 Bot</div>
            <div className="modal-sub">一个实例 = 一条独立进程 + 一个独占端口 + 一套完整的人设/模型/知识/工具/权限/平台接入配置</div>
          </div>
          <button className="icon-btn" onClick={closeCreate} title="关闭">
            ×
          </button>
        </div>

        <div className="wizard-steps">
          {STEPS.map((s, i) => (
            <button key={s.key} type="button" className="wizard-step" data-active={step === i} data-done={step > i} onClick={() => setStep(i)}>
              <span className="wizard-num">{step > i ? '✓' : i + 1}</span>
              <span>
                <b>{s.label}</b>
                <small>{s.hint}</small>
              </span>
            </button>
          ))}
        </div>

        <div className="modal-body">
          {step === 0 && (
            <>
              <div className="field">
                <label>平台</label>
                <div className="plat-pick-groups">
                  {PLATFORM_GROUP_META.map((g) => (
                    <div className="plat-group" key={g.id}>
                      <span className="plat-group-label">{g.label}</span>
                      <div className="plat-pick">
                        {ALL_PLATFORMS.filter((k) => PLATFORM_GROUP[k] === g.id).map((key) => {
                          const meta = platformMeta[key]
                          return (
                            <button key={key} type="button" className="plat-chip" data-active={platform === key} onClick={() => switchPlatform(key)}>
                              <span className="platform-badge" style={{ background: meta.color }}>
                                {meta.short}
                              </span>
                              {meta.label}
                            </button>
                          )
                        })}
                      </div>
                    </div>
                  ))}
                </div>
                <span className="field-hint">
                  当前平台支持 {guide.modes.length} 种接入方式：{guide.modes.map((m) => m.label).join(' / ')}。
                </span>
              </div>

              <div className="form-grid">
                <div className="field">
                  <label>实例名称</label>
                  <input value={name} onChange={(e) => setName(e.target.value)} placeholder="例如：主号 · 社群客服" autoFocus />
                </div>
                <div className="field">
                  <label>账号标识</label>
                  <input
                    value={account}
                    onChange={(e) => setAccount(e.target.value)}
                    placeholder={'例如：' + (ACCOUNT_HINTS[platform] ?? '')}
                  />
                  <span className="field-hint">只做展示与识别；真实凭据走下一步的 secret:// 引用。</span>
                </div>
                <div className="field">
                  <label>角色</label>
                  <input value={role} onChange={(e) => setRole(e.target.value)} placeholder={profile.persona.role || '例如：社群客服'} />
                </div>
                <div className="field">
                  <label>一句话说明</label>
                  <input value={description} onChange={(e) => setDescription(e.target.value)} placeholder="这个 Bot 负责什么、服务谁" />
                </div>
              </div>

              <div className="field">
                <label>绑定工坊项目（可选）</label>
                <select value={projectId} onChange={(e) => setProjectId(e.target.value)}>
                  <option value="">不绑定 · 使用独立配置</option>
                  {projects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} · v{p.version} · {p.status}
                    </option>
                  ))}
                </select>
                <span className="field-hint">
                  {selectedProject
                    ? `将继承「${selectedProject.name}」的知识库、验收口径与发布版本；人设仍可单独改。`
                    : '绑定后可在详情页看到项目、版本和发布记录，避免运行实例与工坊版本脱节。'}
                </span>
              </div>

              <div className="form-grid">
                <div className="field">
                  <label>群 / 会话数</label>
                  <input type="number" min={0} max={999} value={groups} onChange={(e) => setGroups(Number(e.target.value))} />
                </div>
                <div className="field">
                  <label>监听端口</label>
                  <input type="number" min={6101} max={6199} value={port} onChange={(e) => setPort(Number(e.target.value))} />
                  <span className="field-hint">每个实例独占，6101–6199</span>
                </div>
              </div>

              <div className="field">
                <label>启动方式</label>
                <button type="button" className="switch-row" onClick={() => setAutoStart(!autoStart)}>
                  <span className="switch" data-on={autoStart} />
                  <span>
                    <b>{autoStart ? '创建后立即启动' : '只登记，稍后手动启动'}</b>
                    <small>{autoStart ? '运行层马上拉起子进程，健康检查通过后转在线' : '先在实例页里点「启动」再拉起进程'}</small>
                  </span>
                </button>
              </div>
            </>
          )}

          {step === 1 && (
            <>
              <div className="wizard-toolbar">
                <div>
                  <b>这一页决定 Bot 的上限</b>
                  <span>默认配置已可用；建议按业务补角色、知识库、工具和禁止边界。</span>
                </div>
                <button type="button" className="btn btn--sm" onClick={() => resetProfile()}>
                  按当前信息生成推荐配置
                </button>
              </div>
              <BotProfileEditor
                value={profile}
                onChange={(next) => {
                  setProfile(next)
                  setProfileTouched(true)
                }}
                platform={platform}
                name={name}
                sections={['persona', 'model', 'knowledge', 'safety']}
                modesOverride={catalogModes[platform]}
              />
              {selectedProject && (
                <div className="inherit-note">
                  <span className="platform-badge" style={{ background: platformMeta[platform].color }}>
                    {platformMeta[platform].short}
                  </span>
                  已绑定「{selectedProject.name}」v{selectedProject.version}；知识库默认指向该项目，创建后可在详情页继续改。
                </div>
              )}
            </>
          )}

          {step === 2 && (
            <>
              <div className="wizard-toolbar">
                <div>
                  <b>平台接入与凭据引用</b>
                  <span>字段按官方文档列：{guide.label} · {guide.modes.length} 种模式。</span>
                </div>
                <a className="btn btn--sm" href={guide.docs[0]?.url} target="_blank" rel="noreferrer">
                  打开官方文档
                </a>
              </div>
              <BotProfileEditor
                value={profile}
                onChange={(next) => {
                  setProfile(next)
                  setProfileTouched(true)
                }}
                platform={platform}
                name={name}
                sections={['connection']}
                modesOverride={catalogModes[platform]}
              />

              <div className="command-preview-panel">
                <div>
                  <b>启动命令预览</b>
                  <small>运行层会补 profile 摘要；实际凭据由 secret:// 引用在适配器里解析。</small>
                </div>
                <code>node bot-worker.mjs --id {platform}-xx --port {port} --platform {platform}</code>
                <div className="cmd-facts">
                  <span>人设：{profile.persona.role || '未填'}</span>
                  <span>模型：{profile.model.model}</span>
                  <span>工具：{profile.capability.tools.length} 个</span>
                  <span>连接：{profile.connection.mode}</span>
                </div>
              </div>
            </>
          )}

          {error && <div className="form-error">{error}</div>}
        </div>

        <div className="modal-foot">
          <span className="modal-note">
            {step === 0 ? '创建后写入 runtime/bots.json，重启运行层仍保留' : step === 1 ? '配置写入 profile，随实例持久化' : 'Secret 不会落盘，只存 secret:// 引用'}
          </span>
          {step > 0 && (
            <button className="btn" onClick={() => setStep((s) => s - 1)} disabled={busy}>
              上一步
            </button>
          )}
          {step < STEPS.length - 1 ? (
            <button className="btn btn--primary" onClick={goNext} disabled={busy}>
              下一步
            </button>
          ) : (
            <button className="btn btn--primary" onClick={() => void submit()} disabled={busy}>
              {busy ? '正在创建…' : autoStart ? '创建并启动' : '仅创建'}
            </button>
          )}
        </div>
      </div>
    </div>
  )
}
