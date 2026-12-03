/**
 * 角色库：只读角色卡 + 编辑当前 Bot 人设。
 *
 * 角色库本身是静态目录；「编辑人设」只写当前 Bot 的 bots.json。
 * 这里保留在独立文件，避免继续把工坊主页面堆到 1700 行。
 */

import { useEffect, useMemo, useRef, useState } from 'react'
import { errorMessage } from '../../lib/format'
import { useFocusTrap } from '../../lib/focus-trap'
import { getBotProfile, setBotProfile } from '../../lib/hub-api'
import type { BotProfileConfig } from '../../generated'
import { useAgentStore } from '../../stores/agent-store'
import { useRunStore } from '../../stores/run-store'
import { STUDIO_ROLES } from './studio-catalog'
import { StudioCatalogHead } from './studio-catalog-head'

const EMPTY_BOT_PROFILE: BotProfileConfig = {
  persona: null,
  systemPrompt: '',
  model: { provider: null, model: null, temperature: null },
  knowledge: [],
  tools: [],
  permissions: { allow: [], deny: [] },
}

const CHANNEL_OPTIONS = [
  'QQ',
  '飞书',
  'Telegram',
  '微信',
  '企业微信',
  'Slack',
  'Discord',
  '抖音',
  'Minecraft',
  '网页',
  'CLI',
]

interface PersonaDraft {
  roleId: string
  roleName: string
  name: string
  title: string
  summary: string
  boundaries: string
  channels: string[]
  tags: string
}

function linesOf(value: string): string[] {
  return value
    .split('\n')
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

function listOf(value: string): string[] {
  return value
    .split(/[，,、\n]/)
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

export function StudioRoleLibrary({ onBack, surface = 'studio' }: { onBack: () => void; surface?: 'hub' | 'studio' }) {
  const isHub = surface === 'hub'
  const setDraft = useAgentStore((state) => state.setDraft)
  const bots = useRunStore((state) => state.bots)
  const categories = useMemo(() => ['全部', ...Array.from(new Set(STUDIO_ROLES.map((role) => role.category)))], [])
  const [category, setCategory] = useState('全部')
  const [searchQuery, setSearchQuery] = useState('')
  const [selectedId, setSelectedId] = useState(STUDIO_ROLES[0]?.id ?? '')
  const [filled, setFilled] = useState<string | null>(null)
  const [target, setTarget] = useState('')
  const [applying, setApplying] = useState<string | null>(null)
  const [applied, setApplied] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [editing, setEditing] = useState<PersonaDraft | null>(null)
  const [confirming, setConfirming] = useState<(typeof STUDIO_ROLES)[number] | null>(null)
  const [saving, setSaving] = useState(false)
  const [editError, setEditError] = useState<string | null>(null)
  const dialogRef = useRef<HTMLElement | null>(null)
  const confirmRef = useRef<HTMLElement | null>(null)
  useFocusTrap(dialogRef, {
    active: editing !== null,
    onClose: () => {
      if (!saving) setEditing(null)
    },
  })
  useFocusTrap(confirmRef, {
    active: confirming !== null,
    onClose: () => setConfirming(null),
  })
  const normalizedQuery = searchQuery.trim().toLowerCase()
  const roles = (category === '全部' ? STUDIO_ROLES : STUDIO_ROLES.filter((role) => role.category === category)).filter(
    (role) =>
      normalizedQuery.length === 0 ||
      [role.name, role.title, role.category, role.summary, ...role.boundaries, ...role.channels, ...role.tags]
        .join(' ')
        .toLowerCase()
        .includes(normalizedQuery),
  )
  const selectedRole = roles.find((role) => role.id === selectedId) ?? roles[0] ?? null
  const targetBot = bots.find((bot) => bot.botId === target) ?? null
  const channelOptions = Array.from(new Set([...CHANNEL_OPTIONS, ...(editing?.channels ?? [])]))

  const chooseCategory = (nextCategory: string) => {
    const nextRoles =
      nextCategory === '全部' ? STUDIO_ROLES : STUDIO_ROLES.filter((role) => role.category === nextCategory)
    setCategory(nextCategory)
    setSelectedId(nextRoles[0]?.id ?? '')
  }

  const changeTarget = (nextTarget: string) => {
    setTarget(nextTarget)
    // “已写回”属于上一个 Bot，切换目标后不能继续沿用。
    setApplied(null)
    setNotice(null)
  }

  const clearSearch = () => {
    setSearchQuery('')
    setCategory('全部')
  }

  const requestApply = (role: (typeof STUDIO_ROLES)[number]) => {
    if (target.length === 0) {
      setNotice('当前项目还没有 Bot：先在启动台启动 / 登记一个 Bot，再写回人设。')
      return
    }
    setNotice(null)
    setConfirming(role)
  }

  const toggleChannel = (channel: string) => {
    if (editing === null) return
    setEditing({
      ...editing,
      channels: editing.channels.includes(channel)
        ? editing.channels.filter((item) => item !== channel)
        : [...editing.channels, channel],
    })
  }

  // Bot 列表是异步读来的：先给一个默认目标，用户仍可切换。
  useEffect(() => {
    if (bots.length === 0) {
      setTarget('')
      return
    }
    setTarget((current) => (bots.some((bot) => bot.botId === current) ? current : (bots[0]?.botId ?? '')))
  }, [bots])

  /** 把角色卡的真实字段写回选中 Bot 的 `bots.json` profile（带 botsHash，外部改动会被拒绝）。 */
  const applyRole = async (role: (typeof STUDIO_ROLES)[number]) => {
    if (target.length === 0) {
      setNotice('当前项目还没有 Bot：先在启动台启动 / 登记一个 Bot，再写回人设。')
      return
    }
    setApplying(role.id)
    setApplied(null)
    setNotice(null)
    try {
      const profile = await getBotProfile(target)
      const current: BotProfileConfig = profile.profile ?? EMPTY_BOT_PROFILE
      await setBotProfile(
        target,
        {
          ...current,
          persona: {
            name: role.name,
            title: role.title,
            summary: role.summary,
            boundaries: role.boundaries,
            channels: role.channels,
            tags: role.tags,
            source: role.id,
          },
        },
        profile.botsHash,
      )
      setApplied(role.id)
      setNotice(`已写回「${role.name}」→ ${profile.name} 的 bots.json。`)
    } catch (error) {
      setNotice(`写回失败：${errorMessage(error)}`)
    } finally {
      setApplying(null)
    }
  }

  /** 以角色卡为起点打开完整人设编辑；真正保存的仍是当前 Bot，不是这份静态目录。 */
  const beginEdit = (role: (typeof STUDIO_ROLES)[number]) => {
    if (target.length === 0) {
      setNotice('当前项目还没有 Bot：先在启动台启动 / 登记一个 Bot，再编辑人设。')
      return
    }
    setEditing({
      roleId: role.id,
      roleName: role.name,
      name: role.name,
      title: role.title,
      summary: role.summary,
      boundaries: role.boundaries.join('\n'),
      channels: role.channels,
      tags: role.tags.join('、'),
    })
    setEditError(null)
    setNotice(null)
  }

  const saveEditing = async () => {
    if (editing === null) return
    if (target.length === 0) {
      setEditError('当前项目还没有 Bot，无法保存人设。')
      return
    }
    if (editing.name.trim().length === 0) {
      setEditError('人设名不能为空。')
      return
    }
    setSaving(true)
    setEditError(null)
    setApplied(null)
    try {
      const profile = await getBotProfile(target)
      const current: BotProfileConfig = profile.profile ?? EMPTY_BOT_PROFILE
      await setBotProfile(
        target,
        {
          ...current,
          persona: {
            name: editing.name.trim(),
            title: editing.title.trim(),
            summary: editing.summary.trim(),
            boundaries: linesOf(editing.boundaries),
            channels: editing.channels,
            tags: listOf(editing.tags),
            source: editing.roleId,
          },
        },
        profile.botsHash,
      )
      setApplied(editing.roleId)
      setNotice(`已保存「${editing.name.trim()}」→ ${profile.name} 的 bots.json。`)
      setEditing(null)
    } catch (error) {
      setEditError(`保存失败：${errorMessage(error)}`)
    } finally {
      setSaving(false)
    }
  }

  /**
   *
   * 这不是“应用角色到 Bot”：能真实做的是把角色卡翻成一段可编辑的 Agent 指令，
   * 让用户自己审阅后再发；不伪造“已应用到 Bot”的状态。真正的写回走「写回 Bot 人设」。
   */
  const fillDraft = (role: (typeof STUDIO_ROLES)[number]) => {
    setDraft(
      [
        `你是「${role.name}」（${role.title} · ${role.category}）。`,
        `职责：${role.summary}`,
        `边界：${role.boundaries.join('；')}`,
        `渠道：${role.channels.join('、')}`,
        '请先阅读当前项目的 hbot.json 与 src/main.ts，再给出符合这些边界的实现方案；不要越过边界，也不要引入 Node 运行时。',
      ].join('\n'),
    )
    setFilled(role.id)
  }

  return (
    <div className="bd-page bd-page--catalog bd-page--roles" data-surface={surface}>
      <StudioCatalogHead
        eyebrow={isHub ? 'BOT RUNTIME · ROLE LIBRARY' : 'BOT STUDIO · ROLE LIBRARY'}
        icon="users"
        title="角色库"
        detail={
          isHub
            ? '运行侧角色卡：写回当前 Bot 人设，或填进 Agent 草稿；不改模板库与工具。'
            : '角色卡是只读模板；点「编辑人设」可改成当前 Bot 的自定义人设，保存写回 bots.json，不修改模板库。'
        }
        count={`${STUDIO_ROLES.length} 个角色 · 可写回人设`}
        backLabel={isHub ? '返回启动台' : '返回工坊总览'}
        onBack={onBack}
      />
      <div className="bd-catalog-toolbar">
        <label className="bd-catalog-target">
          <span>目标 Bot</span>
          <select value={target} onChange={(event) => changeTarget(event.target.value)} aria-label="目标 Bot">
            {bots.length === 0 ? <option value="">（当前项目没有 Bot）</option> : null}
            {bots.map((bot) => (
              <option key={bot.botId} value={bot.botId}>
                {bot.name} · {bot.platform}
              </option>
            ))}
          </select>
        </label>
        {isHub ? null : (
          <label className="bd-role-search">
            <input
              type="search"
              value={searchQuery}
              onChange={(event) => setSearchQuery(event.target.value)}
              placeholder="搜索角色"
              aria-label="搜索角色"
            />
          </label>
        )}
        {notice === null ? null : (
          <p className="bd-catalog-notice" role="status">
            {notice}
          </p>
        )}
      </div>
      <div className="bd-catalog-toolbar" role="group" aria-label="角色分类">
        {categories.map((item) => (
          <button
            key={item}
            type="button"
            aria-pressed={category === item}
            data-active={category === item}
            className="bd-filter"
            onClick={() => chooseCategory(item)}
          >
            {item}
          </button>
        ))}
        <span className="bd-catalog-toolbar__count">{roles.length} 个</span>
      </div>
      {selectedRole === null ? null : (
        <div className="bd-role-actions" role="region" aria-label="当前角色操作">
          <div className="bd-role-actions__current">
            <span className="bd-role-avatar" style={{ background: selectedRole.color }} aria-hidden="true">
              {selectedRole.name.slice(0, 1)}
            </span>
            <div className="bd-role-actions__name">
              <b aria-live="polite">{selectedRole.name}</b>
              <span>
                {selectedRole.category} · {selectedRole.title}
              </span>
            </div>
          </div>
          <div className="bd-role-actions__buttons">
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              aria-label="编辑人设"
              onClick={() => beginEdit(selectedRole)}
            >
              <span className="bd-role-long">编辑人设</span>
              <span className="bd-role-short">编辑</span>
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--sm"
              aria-label={filled === selectedRole.id ? '已填入 Agent' : '填入 Agent 草稿'}
              onClick={() => fillDraft(selectedRole)}
            >
              <span className="bd-role-long">{filled === selectedRole.id ? '已填入 Agent' : '填入 Agent 草稿'}</span>
              <span className="bd-role-short">{filled === selectedRole.id ? '已填入' : '填入草稿'}</span>
            </button>
            <button
              type="button"
              className="bd-btn bd-btn--sm bd-btn--primary"
              aria-label={
                applying === selectedRole.id ? '写入中…' : applied === selectedRole.id ? '已写回人设' : '写回 Bot 人设'
              }
              disabled={applying !== null}
              onClick={() => requestApply(selectedRole)}
            >
              <span className="bd-role-long">
                {applying === selectedRole.id ? '写入中…' : applied === selectedRole.id ? '已写回人设' : '写回 Bot 人设'}
              </span>
              <span className="bd-role-short">
                {applying === selectedRole.id ? '写入中…' : applied === selectedRole.id ? '已写回' : '写回人设'}
              </span>
            </button>
          </div>
        </div>
      )}
      {roles.length === 0 ? (
        <div className="bd-role-empty" role="status">
          <b>没有匹配「{searchQuery.trim()}」的角色</b>
          <span>换一个关键词，或清空搜索回到全部角色。</span>
          <button type="button" className="bd-btn bd-btn--sm" onClick={clearSearch}>
            清空搜索
          </button>
        </div>
      ) : (
        <section className="bd-catalog-grid" aria-label="角色列表">
          {roles.map((role) => {
            const selected = selectedRole?.id === role.id
            return (
              <article
                key={role.id}
                className="bd-catalog-card bd-catalog-card--role"
                data-kind="role"
                data-selected={selected}
                style={{ borderTopColor: role.color }}
              >
                <div className="bd-catalog-card__top">
                  <span className="bd-role-avatar" style={{ background: role.color }}>
                    {role.name.slice(0, 1)}
                  </span>
                  <span className="bd-chip">
                    {role.category} · {role.title}
                  </span>
                  <span className="bd-role-pick" aria-hidden="true">
                    {selected ? '✓' : ''}
                  </span>
                </div>
                <h2>{role.name}</h2>
                <p title={role.summary}>{role.summary}</p>
                <dl className="bd-catalog-meta">
                  <div>
                    <dt>边界</dt>
                    <dd title={role.boundaries.slice(0, 2).join('；')}>{role.boundaries.slice(0, 2).join('；')}</dd>
                  </div>
                  <div>
                    <dt>渠道</dt>
                    <dd title={role.channels.join(' · ')}>{role.channels.join(' · ')}</dd>
                  </div>
                </dl>
                <footer className="bd-catalog-card__foot">
                  <span>{role.tags.join(' · ')}</span>
                  <span className="bd-role-pick__hint">{selected ? '当前角色' : '点击选择'}</span>
                </footer>
                <button
                  type="button"
                  className="bd-catalog-card__pick"
                  aria-label={`选择角色 ${role.name}`}
                  aria-pressed={selected}
                  onClick={() => setSelectedId(role.id)}
                />
              </article>
            )
          })}
        </section>
      )}
      {confirming === null ? null : (
        <div
          className="bd-persona-backdrop"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && applying === null) setConfirming(null)
          }}
        >
          <section
            ref={confirmRef}
            className="bd-persona-dialog bd-role-confirm"
            role="dialog"
            aria-modal="true"
            aria-label="确认写回 Bot 人设"
            tabIndex={-1}
          >
            <header className="bd-persona-dialog__head">
              <div>
                <h2>写回 Bot 人设？</h2>
                <p>确认后立即覆盖当前 Bot 的 persona 字段，不修改角色库模板。</p>
              </div>
              <button
                type="button"
                className="bd-persona-dialog__close"
                aria-label="关闭"
                onClick={() => setConfirming(null)}
                disabled={applying !== null}
              >
                ×
              </button>
            </header>
            <div className="bd-role-confirm__body">
              <p>
                把「{confirming.name}」的姓名、职位、简介、边界、渠道与标签写回{' '}
                <b>{targetBot?.name ?? '当前 Bot'}</b> 的 bots.json。
              </p>
              <p>systemPrompt、模型、知识与工具权限保持原样；这一步不会撤销，请确认目标 Bot 没选错。</p>
            </div>
            <footer className="bd-persona-dialog__foot">
              <button type="button" className="bd-btn" onClick={() => setConfirming(null)} disabled={applying !== null}>
                取消
              </button>
              <button
                type="button"
                className="bd-btn bd-btn--primary"
                onClick={() => {
                  if (confirming === null) return
                  const role = confirming
                  setConfirming(null)
                  void applyRole(role)
                }}
                disabled={applying !== null}
              >
                确认写回
              </button>
            </footer>
          </section>
        </div>
      )}
      {editing === null ? null : (
        <div
          className="bd-persona-backdrop"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !saving) setEditing(null)
          }}
        >
          <section
            ref={dialogRef}
            className="bd-persona-dialog"
            role="dialog"
            aria-modal="true"
            aria-label="编辑 Bot 人设"
            tabIndex={-1}
          >
            <header className="bd-persona-dialog__head">
              <div>
                <h2>编辑「{editing.roleName}」的人设</h2>
                <p>保存到当前 Bot 的 bots.json；角色库本身不会被修改。</p>
              </div>
              <button
                type="button"
                className="bd-persona-dialog__close"
                aria-label="关闭"
                onClick={() => setEditing(null)}
                disabled={saving}
              >
                ×
              </button>
            </header>
            <div className="bd-persona-dialog__body">
              <div className="bd-form-grid">
                <label>
                  人设名
                  <input
                    aria-label="人设名"
                    value={editing.name}
                    onChange={(event) => setEditing({ ...editing, name: event.target.value })}
                  />
                </label>
                <label>
                  职位
                  <input
                    aria-label="人设职位"
                    value={editing.title}
                    onChange={(event) => setEditing({ ...editing, title: event.target.value })}
                  />
                </label>
                <label className="bd-form-grid__full">
                  简介
                  <textarea
                    aria-label="人设简介"
                    rows={3}
                    value={editing.summary}
                    onChange={(event) => setEditing({ ...editing, summary: event.target.value })}
                  />
                </label>
              </div>
              <div className="bd-form-stack">
                <label>
                  边界（每行一条）
                  <textarea
                    aria-label="人设边界"
                    rows={4}
                    value={editing.boundaries}
                    onChange={(event) => setEditing({ ...editing, boundaries: event.target.value })}
                  />
                </label>
              </div>
              <div className="bd-persona-channels-block">
                <span className="bd-persona-channels-label">渠道（可多选）</span>
                <div className="bd-persona-channels" role="group" aria-label="人设渠道">
                  {channelOptions.map((channel) => {
                    const selected = editing.channels.includes(channel)
                    return (
                      <button
                        key={channel}
                        type="button"
                        className="bd-persona-channel"
                        aria-pressed={selected}
                        onClick={() => toggleChannel(channel)}
                      >
                        <span aria-hidden="true">{selected ? '✓' : '+'}</span>
                        {channel}
                      </button>
                    )
                  })}
                </div>
              </div>
              <div className="bd-form-grid">
                <label>
                  标签（逗号分隔）
                  <input
                    aria-label="人设标签"
                    value={editing.tags}
                    onChange={(event) => setEditing({ ...editing, tags: event.target.value })}
                  />
                </label>
              </div>
              {editError === null ? null : (
                <p className="bd-form-error" role="alert">
                  {editError}
                </p>
              )}
            </div>
            <footer className="bd-persona-dialog__foot">
              <button type="button" className="bd-btn" onClick={() => setEditing(null)} disabled={saving}>
                取消
              </button>
              <button
                type="button"
                className="bd-btn bd-btn--primary"
                onClick={() => void saveEditing()}
                disabled={saving}
              >
                {saving ? '保存中…' : '保存到 Bot'}
              </button>
            </footer>
          </section>
        </div>
      )}
    </div>
  )
}
