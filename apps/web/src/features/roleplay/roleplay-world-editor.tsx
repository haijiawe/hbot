/**
 * 世界书编辑面：按来源切换条目、逐行编辑并整体提交。
 *
 * 从 `roleplay-editors.tsx` 拆出；保存状态与字段组件走 `roleplay-editor-kit`，
 * 不再和角色卡/设置/记忆编辑面挤在同一个 1500 行文件里。
 */

import { useState } from 'react'
import type { BotRoleplaySaveResult, BotRoleplayView } from '../../lib/ipc'
import { EditorActions, Field, SaveNotice, useRoleplaySave } from './roleplay-editor-kit'
export function WorldEditor({
  botId,
  view,
  onSaved,
  onCancel,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
  onCancel: () => void
}) {
  const sources = view.worldBook?.sources ?? []
  const [sourceKind, setSourceKind] = useState(sources[0]?.kind ?? '')
  const active = sources.find((source) => source.kind === sourceKind) ?? sources[0]
  const [rows, setRows] = useState<WorldRow[]>(() => (active ? worldRows(active) : []))
  const [baseHash, setBaseHash] = useState(active?.hash ?? null)
  const [localError, setLocalError] = useState<string | null>(null)
  const save = useRoleplaySave(botId, onSaved)

  if (active === undefined) {
    return (
      <p className="bd-inline-empty">
        没有可编辑的世界书来源。PNG 角色卡的内嵌世界书只读；外挂世界书需要在配置里写 `world`。
      </p>
    )
  }
  const currentKind = active.kind

  function chooseSource(kind: string) {
    const next = sources.find((source) => source.kind === kind)
    if (!next) return
    setSourceKind(kind)
    setRows(worldRows(next))
    setBaseHash(next.hash)
    setLocalError(null)
    save.clear()
  }

  function update(index: number, patch: Partial<WorldRow>) {
    setRows((current) => current.map((row, at) => (at === index ? { ...row, ...patch } : row)))
    setLocalError(null)
  }

  function move(index: number, delta: number) {
    const target = index + delta
    if (target < 0 || target >= rows.length) return
    setRows((current) => {
      const next = [...current]
      const tmp = next[index]!
      next[index] = next[target]!
      next[target] = tmp
      return next
    })
  }

  async function submit() {
    const errors: string[] = []
    const entries: Record<string, unknown>[] = []
    rows.forEach((row, index) => {
      const label = `条目 ${index + 1}`
      const content = row.content.trim()
      if (content === '') errors.push(`${label}正文不能为空。`)
      const keys = splitTags(row.keys)
      if (!row.constant && keys.length === 0) {
        errors.push(`${label}没有主键；除非常驻，否则不会激活。`)
      }
      const selectiveLogic = readInteger(row.selectiveLogic, `${label}触发逻辑`, 0, 3, errors)
      const insertionOrder = readInteger(row.insertionOrder, `${label}插入顺序`, -1_000_000, 1_000_000, errors)
      const depth = readInteger(row.depth, `${label}深度`, 0, 10_000, errors)
      const scanDepth =
        row.scanDepth.trim() === '' ? null : readInteger(row.scanDepth, `${label}扫描深度`, 0, 1_000, errors)
      const sticky = readInteger(row.sticky, `${label}常驻轮数`, 0, 10_000, errors)
      const cooldown = readInteger(row.cooldown, `${label}冷却轮数`, 0, 10_000, errors)
      const delay = readInteger(row.delay, `${label}延迟轮数`, 0, 10_000, errors)
      const probability = readInteger(row.probability, `${label}概率`, 0, 100, errors)
      const groupWeight = readNumber(row.groupWeight, `${label}同组权重`, 0, 100, errors)
      if (!POSITIONS.includes(row.position)) errors.push(`${label}位置不合法。`)
      if (!ROLES.includes(row.role)) errors.push(`${label}深度角色不合法。`)
      entries.push({
        index: row.index,
        keys,
        secondaryKeys: splitTags(row.secondaryKeys),
        comment: row.comment,
        content,
        enabled: row.enabled,
        constant: row.constant,
        selectiveLogic,
        insertionOrder,
        position: row.position,
        depth,
        scanDepth,
        sticky,
        cooldown,
        delay,
        role: row.role,
        probability,
        caseSensitive: row.caseSensitive,
        matchWholeWords: row.matchWholeWords,
        useRegex: row.useRegex,
        group: row.group,
        groupWeight,
      })
    })
    if (errors.length > 0) {
      setLocalError(errors.join(' '))
      return
    }
    const result = await save.run('world', { source: currentKind, entries }, baseHash)
    if (result === null) return
    const updated = result.view.worldBook?.sources.find((source) => source.kind === currentKind)
    if (updated) {
      setRows(worldRows(updated))
      setBaseHash(updated.hash)
    }
  }

  return (
    <div className="bd-rp-edit bd-rp-world-edit">
      <div className="bd-rp-edit__head">
        <div>
          <h3>编辑世界书</h3>
          <p>按来源分别编辑；保存只写当前来源，先校验，再备份。</p>
        </div>
        <EditorActions saving={save.saving} onCancel={onCancel} onSave={submit} />
      </div>
      <SaveNotice state={save.state} />
      {localError !== null ? (
        <p className="bd-rp-save bd-rp-save--error" role="alert">
          {localError}
        </p>
      ) : null}
      {sources.length > 1 ? (
        <div className="bd-rp-world-sources" role="tablist" aria-label="世界书来源">
          {sources.map((source) => (
            <button
              key={source.kind}
              type="button"
              role="tab"
              aria-selected={source.kind === active.kind}
              className={`bd-btn bd-btn--sm${source.kind === active.kind ? ' bd-btn--primary' : ''}`}
              onClick={() => chooseSource(source.kind)}
            >
              {sourceLabel(source.kind)} · {source.entries.length}
            </button>
          ))}
        </div>
      ) : null}
      <div className="bd-rp-world-source-meta">
        <span>{sourceLabel(active.kind)}</span>
        <code>{active.path}</code>
        <span>{rows.length} 条</span>
      </div>
      {view.settings !== null ? (
        <p className="bd-rp-world-budget">
          预算 {Math.round(view.settings.worldBudgetRatio * 100)}% · 默认扫描 {view.settings.scanDepth} 条 ·
          {view.settings.recursiveWorldInfo ? ' 递归开' : ' 递归关'}；预算与默认扫描在“提示词 / 编译设置”里改。
        </p>
      ) : null}
      <p className="bd-rp-hint">
        保存会整体替换「{sourceLabel(active.kind)}」这一层的可读条目；删除在保存后生效，写前会备份。
        切换来源会放弃当前未保存改动。
      </p>
      {rows.length === 0 ? <p className="bd-inline-empty">这一层还没有条目，点“新增条目”开始。</p> : null}
      <div className="bd-rp-world-list">
        {rows.map((row, index) => {
          const title = row.comment.trim() || `条目 ${index + 1}`
          return (
            <details className="bd-rp-world-entry" key={row.key} open={row.index === null ? true : undefined}>
              <summary>
                <span className="bd-rp-world-entry__title">{title}</span>
                <span className="bd-rp-world-entry__keys">
                  {row.keys.trim() === '' ? (row.constant ? '常驻' : '无主键') : row.keys}
                </span>
                <span className="bd-rp-world-entry__chips">
                  {row.constant ? <span className="bd-chip bd-chip--ok">常驻</span> : null}
                  {!row.enabled ? <span className="bd-chip">停用</span> : null}
                  <span className="bd-chip">{positionLabel(row.position)}</span>
                  <span className="bd-chip">order {row.insertionOrder || '0'}</span>
                </span>
                <span className="bd-rp-world-entry__actions">
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm"
                    disabled={index === 0}
                    onClick={(event) => {
                      event.preventDefault()
                      event.stopPropagation()
                      move(index, -1)
                    }}
                  >
                    上移
                  </button>
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm"
                    disabled={index === rows.length - 1}
                    onClick={(event) => {
                      event.preventDefault()
                      event.stopPropagation()
                      move(index, 1)
                    }}
                  >
                    下移
                  </button>
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm bd-rp-danger"
                    onClick={(event) => {
                      event.preventDefault()
                      event.stopPropagation()
                      setRows((current) => current.filter((_, at) => at !== index))
                      setLocalError(null)
                    }}
                  >
                    删除
                  </button>
                </span>
              </summary>
              <div className="bd-rp-world-fields">
                <div className="bd-rp-edit__grid">
                  <Field
                    label="备注 / 名称"
                    value={row.comment}
                    onChange={(value) => update(index, { comment: value })}
                  />
                  <Field
                    label="主键（逗号分隔）"
                    value={row.keys}
                    onChange={(value) => update(index, { keys: value })}
                    hint="常驻条目可以留空"
                  />
                  <Field
                    label="次级键（逗号分隔）"
                    value={row.secondaryKeys}
                    onChange={(value) => update(index, { secondaryKeys: value })}
                  />
                </div>
                <Field
                  label="正文"
                  value={row.content}
                  onChange={(value) => update(index, { content: value })}
                  rows={4}
                />
                <div className="bd-rp-edit__grid">
                  <label className="bd-rp-field bd-rp-field--check">
                    <span>启用</span>
                    <input
                      type="checkbox"
                      checked={row.enabled}
                      onChange={(event) => update(index, { enabled: event.target.checked })}
                    />
                  </label>
                  <label className="bd-rp-field bd-rp-field--check">
                    <span>常驻</span>
                    <input
                      type="checkbox"
                      checked={row.constant}
                      onChange={(event) => update(index, { constant: event.target.checked })}
                    />
                  </label>
                  <label className="bd-rp-field">
                    <span>位置</span>
                    <select
                      className="bd-input"
                      value={row.position}
                      onChange={(event) => update(index, { position: event.target.value })}
                    >
                      {POSITION_OPTIONS.map((option) => (
                        <option key={option.value} value={option.value}>
                          {option.label}
                        </option>
                      ))}
                    </select>
                  </label>
                  <Field
                    label="深度"
                    value={row.depth}
                    onChange={(value) => update(index, { depth: value })}
                    hint="at_depth 时生效"
                  />
                  <Field
                    label="插入顺序"
                    value={row.insertionOrder}
                    onChange={(value) => update(index, { insertionOrder: value })}
                    hint="越大越靠前"
                  />
                  <Field
                    label="扫描深度"
                    value={row.scanDepth}
                    onChange={(value) => update(index, { scanDepth: value })}
                    hint="留空用全局默认"
                  />
                  <Field
                    label="触发概率 %"
                    value={row.probability}
                    onChange={(value) => update(index, { probability: value })}
                  />
                  <label className="bd-rp-field">
                    <span>触发逻辑</span>
                    <select
                      className="bd-input"
                      value={row.selectiveLogic}
                      onChange={(event) => update(index, { selectiveLogic: event.target.value })}
                    >
                      <option value="0">AND ANY</option>
                      <option value="1">AND ALL</option>
                      <option value="2">NOT ANY</option>
                      <option value="3">NOT ALL</option>
                    </select>
                  </label>
                  <label className="bd-rp-field">
                    <span>深度角色</span>
                    <select
                      className="bd-input"
                      value={row.role}
                      onChange={(event) => update(index, { role: event.target.value })}
                    >
                      {ROLES.map((role) => (
                        <option key={role} value={role}>
                          {role}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
                <div className="bd-rp-edit__grid">
                  <Field label="常驻轮数" value={row.sticky} onChange={(value) => update(index, { sticky: value })} />
                  <Field
                    label="冷却轮数"
                    value={row.cooldown}
                    onChange={(value) => update(index, { cooldown: value })}
                  />
                  <Field label="延迟轮数" value={row.delay} onChange={(value) => update(index, { delay: value })} />
                  <Field
                    label="inclusion group"
                    value={row.group}
                    onChange={(value) => update(index, { group: value })}
                  />
                  <Field
                    label="同组权重"
                    value={row.groupWeight}
                    onChange={(value) => update(index, { groupWeight: value })}
                  />
                </div>
                <div className="bd-rp-edit__grid">
                  <label className="bd-rp-field bd-rp-field--check">
                    <span>区分大小写</span>
                    <input
                      type="checkbox"
                      checked={row.caseSensitive}
                      onChange={(event) => update(index, { caseSensitive: event.target.checked })}
                    />
                  </label>
                  <label className="bd-rp-field bd-rp-field--check">
                    <span>整词匹配</span>
                    <input
                      type="checkbox"
                      checked={row.matchWholeWords}
                      onChange={(event) => update(index, { matchWholeWords: event.target.checked })}
                    />
                  </label>
                  <label className="bd-rp-field bd-rp-field--check">
                    <span>正则主键</span>
                    <input
                      type="checkbox"
                      checked={row.useRegex}
                      onChange={(event) => update(index, { useRegex: event.target.checked })}
                    />
                  </label>
                </div>
              </div>
            </details>
          )
        })}
      </div>
      <button
        type="button"
        className="bd-btn bd-btn--sm bd-rp-world-add"
        onClick={() => setRows((current) => [...current, blankWorldRow()])}
      >
        新增条目
      </button>
    </div>
  )
}

interface WorldRow {
  key: string
  index: number | null
  keys: string
  secondaryKeys: string
  comment: string
  content: string
  enabled: boolean
  constant: boolean
  selectiveLogic: string
  insertionOrder: string
  position: string
  depth: string
  scanDepth: string
  sticky: string
  cooldown: string
  delay: string
  role: string
  probability: string
  caseSensitive: boolean
  matchWholeWords: boolean
  useRegex: boolean
  group: string
  groupWeight: string
}

const POSITIONS = ['before_char', 'after_char', 'at_depth', 'example_top', 'example_bottom']
const ROLES = ['system', 'user', 'assistant']
const POSITION_OPTIONS = [
  { value: 'before_char', label: '角色前' },
  { value: 'after_char', label: '角色后' },
  { value: 'at_depth', label: '按深度' },
  { value: 'example_top', label: '示例前' },
  { value: 'example_bottom', label: '示例后' },
]

let worldRowSequence = 0

function worldRows(source: NonNullable<BotRoleplayView['worldBook']>['sources'][number]): WorldRow[] {
  return source.entries.map((entry) => ({
    key: `entry-${entry.index}`,
    index: entry.index,
    keys: entry.keys.join(', '),
    secondaryKeys: entry.secondaryKeys.join(', '),
    comment: entry.comment,
    content: entry.content,
    enabled: entry.enabled,
    constant: entry.constant,
    selectiveLogic: String(entry.selectiveLogic),
    insertionOrder: String(entry.insertionOrder),
    position: entry.position,
    depth: String(entry.depth),
    scanDepth: entry.scanDepth === null ? '' : String(entry.scanDepth),
    sticky: String(entry.sticky),
    cooldown: String(entry.cooldown),
    delay: String(entry.delay),
    role: entry.role,
    probability: String(entry.probability),
    caseSensitive: entry.caseSensitive,
    matchWholeWords: entry.matchWholeWords,
    useRegex: entry.useRegex,
    group: entry.group,
    groupWeight: String(entry.groupWeight),
  }))
}

function blankWorldRow(): WorldRow {
  worldRowSequence += 1
  return {
    key: `new-${worldRowSequence}`,
    index: null,
    keys: '',
    secondaryKeys: '',
    comment: '',
    content: '',
    enabled: true,
    constant: false,
    selectiveLogic: '0',
    insertionOrder: '10',
    position: 'before_char',
    depth: '4',
    scanDepth: '',
    sticky: '0',
    cooldown: '0',
    delay: '0',
    role: 'system',
    probability: '100',
    caseSensitive: false,
    matchWholeWords: false,
    useRegex: false,
    group: '',
    groupWeight: '100',
  }
}

function readInteger(text: string, label: string, min: number, max: number, errors: string[]): number {
  const value = Number(text)
  if (!Number.isInteger(value) || value < min || value > max) {
    errors.push(`${label}必须是 ${min}–${max} 的整数。`)
    return min
  }
  return value
}

function readNumber(text: string, label: string, min: number, max: number, errors: string[]): number {
  const value = Number(text)
  if (!Number.isFinite(value) || value < min || value > max) {
    errors.push(`${label}必须是 ${min}–${max} 的数字。`)
    return min
  }
  return value
}

function sourceLabel(kind: string): string {
  return kind === 'external' ? '外挂世界书' : '角色卡内嵌'
}

function positionLabel(position: string): string {
  return POSITION_OPTIONS.find((option) => option.value === position)?.label ?? position
}

function splitTags(text: string): string[] {
  return text
    .split(',')
    .map((tag) => tag.trim())
    .filter((tag) => tag !== '')
}
