/**
 * 角色扮演驾驶舱的编辑面。
 *
 * 这里只提交用户改过的字段；`baseHash` 直接来自上一次 `bot_roleplay` 的
 * 文件哈希，保存冲突由后端拒绝，不在前端假装成功。所有写操作都会走
 * `bot.roleplay-save`，试聊仍走 `bot.chat`。
 */

import { useEffect, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { errorMessage } from '../../lib/format'
import {
  createBotRoleplayCard,
  listBotRoleplayBackups,
  restoreBotRoleplay,
} from '../../lib/hub-api'
import type {
  BotRoleplayBackupView,
  BotRoleplayCardDraft,
  BotRoleplaySaveResult,
  BotRoleplayView,
} from '../../lib/ipc'
import {
  EditorActions,
  Field,
  SaveNotice,
  useRoleplaySave,
} from './roleplay-editor-kit'

export { SaveNotice } from './roleplay-editor-kit'
export { WorldEditor } from './roleplay-world-editor'

type CardEdit = NonNullable<BotRoleplayView['cardEdit']>
type Settings = NonNullable<BotRoleplayView['settings']>

/** 编译顺序里的稳定块名；只影响 system 的拼接顺序，不改变每块内容。 */
const DEFAULT_PROMPT_ORDER = [
  'system',
  'persona',
  'world_before',
  'character_description',
  'character_personality',
  'scenario',
  'world_after',
  'memory',
  'author_note',
  'depth_prompt',
  'examples',
  'post_history',
] as const

const PROMPT_BLOCK_LABELS: Record<string, string> = {
  system: '主指令',
  persona: '用户 persona',
  world_before: '世界书（角色前）',
  character_description: '角色描述',
  character_personality: '角色性格',
  scenario: '场景',
  world_after: '世界书（角色后）',
  memory: '长期记忆',
  author_note: '作者注',
  depth_prompt: '深度提示',
  examples: '示例对话',
  post_history: '后置指令',
}

const EMPTY_CARD: BotRoleplayCardDraft = {
  name: '',
  description: '',
  personality: '',
  scenario: '',
  firstMes: '',
  mesExample: '',
  systemPrompt: '',
  postHistory: '',
  creatorNotes: '',
  tags: [],
}

/**
 * 第一张角色卡向导。
 *
 * 只负责新建：后端在没有 `character` 且读不到卡时才写；已有卡会拒绝。
 * 不内置示例角色，所有字段来自用户输入。显式写入 v2 JSON，后续仍可在
 * 驾驶舱里逐字段编辑。
 */
export function FirstCardWizard({
  botId,
  configHash,
  onSaved,
  onCancel,
}: {
  botId: string
  configHash: string | null
  onSaved: (result: BotRoleplaySaveResult) => void
  onCancel: () => void
}) {
  const [draft, setDraft] = useState<BotRoleplayCardDraft>(EMPTY_CARD)
  const [tags, setTags] = useState('')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)

  function update<K extends keyof BotRoleplayCardDraft>(
    key: K,
    value: BotRoleplayCardDraft[K],
  ) {
    setDraft((current) => ({ ...current, [key]: value }))
    setError(null)
  }

  async function submit() {
    if (saving) return
    if (draft.name.trim() === '') {
      setError('先写角色名。')
      return
    }
    if (draft.description.trim() === '' && draft.firstMes.trim() === '') {
      setError('角色描述和开场白至少写一段。')
      return
    }
    setSaving(true)
    setError(null)
    try {
      const result = await createBotRoleplayCard(
        botId,
        { ...draft, tags: splitTags(tags) },
        configHash,
      )
      onSaved(result)
    } catch (cause: unknown) {
      setError(errorMessage(cause))
    } finally {
      setSaving(false)
    }
  }

  return (
    <section className="bd-card bd-rp-wizard" aria-label="创建第一张角色卡">
      <div className="bd-rp-edit__head">
        <div>
          <span className="bd-kicker">FIRST CARD</span>
          <h3>创建第一张角色卡</h3>
          <p>写到 <code>cards/&lt;角色名&gt;.json</code>，并把 <code>character</code> 合并进当前配置；已有卡不会被覆盖。</p>
        </div>
        <div className="bd-rp-edit__actions">
          <button type="button" className="bd-btn bd-btn--sm" onClick={onCancel} disabled={saving}>
            取消
          </button>
          <button
            type="button"
            className="bd-btn bd-btn--primary bd-btn--sm"
            onClick={() => void submit()}
            disabled={saving}
          >
            {saving ? '创建中…' : '创建并启用'}
          </button>
        </div>
      </div>
      {error !== null ? (
        <p className="bd-rp-save bd-rp-save--error" role="alert">
          {error}
        </p>
      ) : null}
      <div className="bd-rp-edit__grid">
        <Field label="角色名" value={draft.name} onChange={(value) => update('name', value)} />
        <Field
          label="标签"
          value={tags}
          onChange={(value) => {
            setTags(value)
            setError(null)
          }}
          hint="用逗号分隔"
        />
      </div>
      <Field
        label="开场白"
        value={draft.firstMes}
        onChange={(value) => update('firstMes', value)}
        rows={4}
        hint="创建后的第一句；正式会话会把它写进真实开场消息"
      />
      <Field
        label="角色描述"
        value={draft.description}
        onChange={(value) => update('description', value)}
        rows={5}
      />
      <div className="bd-rp-edit__grid">
        <Field
          label="性格"
          value={draft.personality}
          onChange={(value) => update('personality', value)}
          rows={3}
        />
        <Field
          label="场景"
          value={draft.scenario}
          onChange={(value) => update('scenario', value)}
          rows={3}
        />
      </div>
      <Field
        label="示例对话"
        value={draft.mesExample}
        onChange={(value) => update('mesExample', value)}
        rows={4}
        hint="用 <START> 分隔；可留空"
      />
      <Field
        label="System Prompt"
        value={draft.systemPrompt}
        onChange={(value) => update('systemPrompt', value)}
        rows={3}
        hint="卡片自带；可留空"
      />
      <Field
        label="作者备注"
        value={draft.creatorNotes}
        onChange={(value) => update('creatorNotes', value)}
        rows={2}
        hint="不进入提示词"
      />
    </section>
  )
}

export function CardEditor({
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
  const source = view.cardEdit
  const [draft, setDraft] = useState<CardEdit | null>(source)
  const [baseHash, setBaseHash] = useState(view.cardHash)
  const [localError, setLocalError] = useState<string | null>(null)
  const save = useRoleplaySave(botId, onSaved)
  if (source === null) return <p className="bd-inline-empty">没有可编辑的角色卡全文。</p>
  if (draft === null) return null
  const original: CardEdit = source

  function update<K extends keyof CardEdit>(key: K, value: CardEdit[K]) {
    setDraft((current) => (current === null ? current : { ...current, [key]: value }))
    setLocalError(null)
  }

  async function submit() {
    if (draft === null) return
    const patch: Record<string, unknown> = {}
    if (draft.name !== original.name) patch.name = draft.name
    if (draft.firstMes !== original.firstMes) patch.firstMes = draft.firstMes
    if (draft.description !== original.description) patch.description = draft.description
    if (draft.personality !== original.personality) patch.personality = draft.personality
    if (draft.scenario !== original.scenario) patch.scenario = draft.scenario
    if (draft.mesExample !== original.mesExample) patch.mesExample = draft.mesExample
    if (draft.systemPrompt !== original.systemPrompt) patch.systemPrompt = draft.systemPrompt
    if (draft.postHistory !== original.postHistory) patch.postHistory = draft.postHistory
    if (draft.creatorNotes !== original.creatorNotes) patch.creatorNotes = draft.creatorNotes
    const tags = splitTags(draft.tags.join(','))
    if (!sameList(tags, original.tags)) patch.tags = tags
    if (!sameList(draft.alternateGreetings, original.alternateGreetings)) {
      patch.alternateGreetings = draft.alternateGreetings.filter((text) => text.trim() !== '')
    }
    if (Object.keys(patch).length === 0) {
      setLocalError('没有改动需要保存。')
      return
    }
    if (draft.name.trim() === '' && draft.description.trim() === '' && draft.firstMes.trim() === '') {
      setLocalError('角色名、描述、开场白不能同时为空。')
      return
    }
    const result = await save.run('card', patch, baseHash)
    if (result !== null) setBaseHash(result.view.cardHash)
  }

  return (
    <div className="bd-rp-edit">
      <div className="bd-rp-edit__head">
        <div>
          <h3>编辑角色卡</h3>
          <p>只写回你改过的字段；未知字段和其余 JSON 结构不动。PNG 卡请先用 JSON 卡。</p>
        </div>
        <EditorActions saving={save.saving} onCancel={onCancel} onSave={submit} />
      </div>
      <SaveNotice state={save.state} />
      {localError !== null ? <p className="bd-rp-save bd-rp-save--error" role="alert">{localError}</p> : null}
      <div className="bd-rp-edit__grid">
        <Field label="角色名" value={draft.name} onChange={(value) => update('name', value)} />
        <Field label="标签" value={draft.tags.join(', ')} onChange={(value) => update('tags', splitTags(value))} hint="用逗号分隔" />
      </div>
      <Field label="开场白" value={draft.firstMes} onChange={(value) => update('firstMes', value)} rows={4} />
      <Field
        label="备选开场白"
        value={draft.alternateGreetings.join('\n---\n')}
        onChange={(value) => update('alternateGreetings', splitGreetings(value))}
        rows={4}
        hint="多条用单独一行 --- 分隔；留空表示没有备选开场白"
      />
      <Field label="角色描述" value={draft.description} onChange={(value) => update('description', value)} rows={6} />
      <div className="bd-rp-edit__grid">
        <Field label="性格" value={draft.personality} onChange={(value) => update('personality', value)} rows={4} />
        <Field label="场景" value={draft.scenario} onChange={(value) => update('scenario', value)} rows={4} />
      </div>
      <Field label="System Prompt" value={draft.systemPrompt} onChange={(value) => update('systemPrompt', value)} rows={5} />
      <Field label="Post History" value={draft.postHistory} onChange={(value) => update('postHistory', value)} rows={4} />
      <Field label="示例对话" value={draft.mesExample} onChange={(value) => update('mesExample', value)} rows={6} hint="保留 <START> 分隔；只影响试聊与模型调用" />
      <Field label="作者备注" value={draft.creatorNotes} onChange={(value) => update('creatorNotes', value)} rows={3} hint="不进入提示词" />
    </div>
  )
}

export function SettingsEditor({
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
  const source = view.settings
  const [draft, setDraft] = useState(() => (source === null ? null : settingsDraft(source)))
  const [baseHash, setBaseHash] = useState(view.configHash)
  const [localError, setLocalError] = useState<string | null>(null)
  const save = useRoleplaySave(botId, onSaved)
  if (source === null || draft === null) return <p className="bd-inline-empty">没有可编辑的编译设置。</p>
  const original: Settings = source

  function update<K extends keyof SettingsDraft>(key: K, value: SettingsDraft[K]) {
    setDraft((current) => (current === null ? current : { ...current, [key]: value }))
    setLocalError(null)
  }

  function movePromptBlock(index: number, delta: number) {
    if (draft === null) return
    const blocks = draft.promptOrder.split('\n').filter((block) => block !== '')
    const target = index + delta
    if (target < 0 || target >= blocks.length) return
    const next = [...blocks]
    const [moved] = next.splice(index, 1)
    if (moved === undefined) return
    next.splice(target, 0, moved)
    update('promptOrder', next.join('\n'))
  }

  async function submit() {
    if (draft === null) return
    const patch: Record<string, unknown> = {}
    if (draft.userName !== original.userName) patch.user_name = draft.userName
    if (draft.persona !== original.persona) patch.user_persona = draft.persona
    if (draft.authorNote !== original.authorNote) patch.author_note = draft.authorNote
    if (draft.storyString !== original.storyString) patch.story_string = draft.storyString
    if (draft.contextTemplate !== original.contextTemplate) patch.context_template = draft.contextTemplate
    if (draft.tokenizer !== original.tokenizer) patch.tokenizer = draft.tokenizer
    if (draft.authorNoteRole !== original.authorNoteRole) patch.author_note_role = draft.authorNoteRole
    if (draft.recursiveWorldInfo !== original.recursiveWorldInfo) {
      patch.recursive_world_info = draft.recursiveWorldInfo
    }
    if (draft.armor !== original.armor) {
      patch.armor = draft.armor
    }
    if (draft.promptOrder !== original.promptOrder.join('\n')) {
      patch.prompt_order = draft.promptOrder.split('\n').filter((block) => block !== '')
    }
    const budget = Number(draft.worldBudgetRatio)
    if (!Number.isFinite(budget) || budget < 0 || budget > 100) {
      setLocalError('世界书预算必须是 0–100 的百分比。')
      return
    }
    if (Math.abs(budget / 100 - original.worldBudgetRatio) > 1e-6) {
      patch.world_budget_ratio = budget / 100
    }
    const errors: string[] = []
    const numbers: { key: string; value: string; original: number; min: number; max: number; label: string }[] = [
      { key: 'max_context', value: draft.maxContext, original: original.maxContext, min: 512, max: 131_072, label: '上下文预算' },
      { key: 'memory_limit', value: draft.memoryLimit, original: original.memoryLimit, min: 0, max: 20, label: '记忆条数' },
      { key: 'scan_depth', value: draft.scanDepth, original: original.scanDepth, min: 0, max: 1_000, label: '扫描深度' },
      { key: 'max_recursion_steps', value: draft.maxRecursionSteps, original: original.maxRecursionSteps, min: 0, max: 10, label: '递归步数' },
      { key: 'min_activations', value: draft.minActivations, original: original.minActivations, min: 0, max: 100, label: '最少激活' },
      { key: 'min_activations_depth_max', value: draft.minActivationsDepthMax, original: original.minActivationsDepthMax, min: 0, max: 1_000, label: '补激活上限' },
      { key: 'author_note_depth', value: draft.authorNoteDepth, original: original.authorNoteDepth, min: 0, max: 10_000, label: '作者注深度' },
      { key: 'author_note_interval', value: draft.authorNoteInterval, original: original.authorNoteInterval, min: 0, max: 1_000, label: '作者注间隔' },
      { key: 'utc_offset_minutes', value: draft.utcOffsetMinutes, original: original.utcOffsetMinutes, min: -720, max: 840, label: '时区偏移' },
    ]
    for (const item of numbers) {
      const parsed = Number(item.value)
      if (!Number.isInteger(parsed) || parsed < item.min || parsed > item.max) {
        errors.push(`${item.label}必须是 ${item.min}–${item.max} 的整数。`)
        continue
      }
      if (parsed !== item.original) patch[item.key] = parsed
    }
    const temperature = draft.temperature.trim()
    if (temperature === '') {
      if (original.temperature !== null) patch.temperature = null
    } else {
      const parsed = Number(temperature)
      if (!Number.isFinite(parsed) || parsed < 0 || parsed > 2) {
        errors.push('温度必须是 0–2 的数字，或留空跟随模型默认。')
      } else if (
        original.temperature === null ||
        Math.abs(parsed - original.temperature) > 1e-6
      ) {
        patch.temperature = parsed
      }
    }
    if (errors.length > 0) {
      setLocalError(errors.join(' '))
      return
    }
    if (Object.keys(patch).length === 0) {
      setLocalError('没有改动需要保存。')
      return
    }
    const result = await save.run('config', patch, baseHash)
    if (result !== null) setBaseHash(result.view.configHash)
  }

  return (
    <div className="bd-rp-edit">
      <div className="bd-rp-edit__head">
        <div>
          <h3>编辑编译设置</h3>
          <p>写回 <code>.hbot/roleplay/&lt;botId&gt;.json</code>；只写改动字段，先校验，再备份。</p>
        </div>
        <EditorActions saving={save.saving} onCancel={onCancel} onSave={submit} />
      </div>
      <SaveNotice state={save.state} />
      {localError !== null ? <p className="bd-rp-save bd-rp-save--error" role="alert">{localError}</p> : null}
      <div className="bd-rp-edit__grid">
        <Field label="用户名 {{user}}" value={draft.userName} onChange={(value) => update('userName', value)} />
        <Field label="时区偏移（分钟）" value={draft.utcOffsetMinutes} onChange={(value) => update('utcOffsetMinutes', value)} hint="480 = UTC+8" />
      </div>
      <Field label="用户 persona" value={draft.persona} onChange={(value) => update('persona', value)} rows={4} />
      <div className="bd-rp-edit__grid">
        <Field label="上下文预算" value={draft.maxContext} onChange={(value) => update('maxContext', value)} />
        <Field label="世界书预算（%）" value={draft.worldBudgetRatio} onChange={(value) => update('worldBudgetRatio', value)} hint="0–100，默认 25" />
        <Field label="每轮记忆条数" value={draft.memoryLimit} onChange={(value) => update('memoryLimit', value)} />
        <Field label="扫描深度" value={draft.scanDepth} onChange={(value) => update('scanDepth', value)} />
        <Field label="温度" value={draft.temperature} onChange={(value) => update('temperature', value)} hint="留空跟随模型" />
        <label className="bd-rp-field">
          <span>tokenizer</span>
          <select className="bd-input" value={draft.tokenizer} onChange={(event) => update('tokenizer', event.target.value)}>
            <option value="estimate">estimate</option>
            <option value="cl100k_base">cl100k_base</option>
            <option value="o200k_base">o200k_base</option>
          </select>
        </label>
        <label className="bd-rp-field bd-rp-field--check">
          <span>递归世界书</span>
          <input
            type="checkbox"
            checked={draft.recursiveWorldInfo}
            onChange={(event) => update('recursiveWorldInfo', event.target.checked)}
          />
        </label>
        <label className="bd-rp-field bd-rp-field--check">
          <span>角色卡护甲</span>
          <input
            type="checkbox"
            checked={draft.armor}
            onChange={(event) => update('armor', event.target.checked)}
          />
        </label>
      </div>
      <p className="bd-roleplay__hint">
        护甲在 system 末尾追加最高优先级边界，降低常见破甲、出戏和提示词套取；默认开启。关闭后完全按角色卡与世界书编译，不追加边界。
      </p>
      <div className="bd-rp-edit__grid">
        <Field label="递归步数" value={draft.maxRecursionSteps} onChange={(value) => update('maxRecursionSteps', value)} />
        <Field label="最少激活" value={draft.minActivations} onChange={(value) => update('minActivations', value)} />
        <Field label="补激活上限" value={draft.minActivationsDepthMax} onChange={(value) => update('minActivationsDepthMax', value)} />
      </div>
      <Field label="作者注" value={draft.authorNote} onChange={(value) => update('authorNote', value)} rows={3} />
      <div className="bd-rp-edit__grid">
        <Field label="作者注深度" value={draft.authorNoteDepth} onChange={(value) => update('authorNoteDepth', value)} />
        <Field label="作者注间隔" value={draft.authorNoteInterval} onChange={(value) => update('authorNoteInterval', value)} />
        <label className="bd-rp-field">
          <span>作者注角色</span>
          <select className="bd-input" value={draft.authorNoteRole} onChange={(event) => update('authorNoteRole', event.target.value)}>
            <option value="system">system</option>
            <option value="user">user</option>
            <option value="assistant">assistant</option>
          </select>
        </label>
      </div>
      <section className="bd-rp-order" aria-label="编译顺序">
        <header>
          <div>
            <h4>system 编译顺序</h4>
            <p>只改变区块拼接顺序；每块自己的内容和是否为空仍按角色卡、世界书与设置决定。</p>
          </div>
          <button
            type="button"
            className="bd-btn bd-btn--sm"
            onClick={() => update('promptOrder', DEFAULT_PROMPT_ORDER.join('\n'))}
            disabled={draft.promptOrder === DEFAULT_PROMPT_ORDER.join('\n')}
          >
            恢复默认
          </button>
        </header>
        <ol>
          {draft.promptOrder
            .split('\n')
            .filter((block) => block !== '')
            .map((block, index, blocks) => (
              <li key={block}>
                <span className="bd-rp-order__index">{index + 1}</span>
                <span className="bd-rp-order__name">
                  {PROMPT_BLOCK_LABELS[block] ?? block}
                  <code>{block}</code>
                </span>
                <span className="bd-rp-order__actions">
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm"
                    aria-label={`上移 ${block}`}
                    disabled={index === 0}
                    onClick={() => movePromptBlock(index, -1)}
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    className="bd-btn bd-btn--sm"
                    aria-label={`下移 ${block}`}
                    disabled={index === blocks.length - 1}
                    onClick={() => movePromptBlock(index, 1)}
                  >
                    ↓
                  </button>
                </span>
              </li>
            ))}
        </ol>
      </section>
      <Field label="story string" value={draft.storyString} onChange={(value) => update('storyString', value)} rows={5} hint="留空按默认区块拼" />
      <Field label="context template" value={draft.contextTemplate} onChange={(value) => update('contextTemplate', value)} rows={4} hint="留空原样发送消息" />
    </div>
  )
}

interface SettingsDraft {
  userName: string
  persona: string
  maxContext: string
  worldBudgetRatio: string
  memoryLimit: string
  scanDepth: string
  recursiveWorldInfo: boolean
  armor: boolean
  maxRecursionSteps: string
  minActivations: string
  minActivationsDepthMax: string
  authorNote: string
  authorNoteDepth: string
  authorNoteInterval: string
  authorNoteRole: string
  storyString: string
  contextTemplate: string
  promptOrder: string
  tokenizer: string
  temperature: string
  utcOffsetMinutes: string
}

function formatTemperature(value: number | null): string {
  if (value === null) return ''
  // 后端是 f32，0.4 回来会变成 0.4000000059604645；输入框只展示可读精度。
  return String(Number(value.toFixed(3)))
}

function settingsDraft(settings: Settings): SettingsDraft {
  return {
    userName: settings.userName,
    persona: settings.persona,
    maxContext: String(settings.maxContext),
    worldBudgetRatio: String(Number((settings.worldBudgetRatio * 100).toFixed(1))),
    memoryLimit: String(settings.memoryLimit),
    scanDepth: String(settings.scanDepth),
    recursiveWorldInfo: settings.recursiveWorldInfo,
    armor: settings.armor,
    maxRecursionSteps: String(settings.maxRecursionSteps),
    minActivations: String(settings.minActivations),
    minActivationsDepthMax: String(settings.minActivationsDepthMax),
    authorNote: settings.authorNote,
    authorNoteDepth: String(settings.authorNoteDepth),
    authorNoteInterval: String(settings.authorNoteInterval),
    authorNoteRole: settings.authorNoteRole,
    storyString: settings.storyString,
    contextTemplate: settings.contextTemplate,
    promptOrder: settings.promptOrder.join('\n'),
    tokenizer: settings.tokenizer,
    temperature: formatTemperature(settings.temperature),
    utcOffsetMinutes: String(settings.utcOffsetMinutes),
  }
}

export function VariablesEditor({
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
  const [rows, setRows] = useState<VariableRow[]>(() => variableRows(view))
  const [baseHash, setBaseHash] = useState(view.variablesHash)
  const [localError, setLocalError] = useState<string | null>(null)
  const save = useRoleplaySave(botId, onSaved)

  function update(index: number, patch: Partial<VariableRow>) {
    setRows((current) => current.map((row, at) => (at === index ? { ...row, ...patch } : row)))
    setLocalError(null)
  }

  function add(scope: 'chat' | 'global') {
    setRows((current) => [...current, { scope, key: '', value: 'null' }])
    setLocalError(null)
  }

  async function submit() {
    const chat: Record<string, unknown> = {}
    const global: Record<string, unknown> = {}
    const seen = new Set<string>()
    for (const row of rows) {
      const key = row.key.trim()
      if (key === '') {
        setLocalError('变量名不能为空。')
        return
      }
      const marker = `${row.scope}:${key}`
      if (seen.has(marker)) {
        setLocalError(`变量 \`${key}\` 在 ${row.scope === 'chat' ? '局部' : '全局'}作用域里重复。`)
        return
      }
      seen.add(marker)
      let value: unknown
      try {
        value = JSON.parse(row.value)
      } catch {
        setLocalError(`变量 \`${key}\` 的值不是合法 JSON；字符串请加引号。`)
        return
      }
      ;(row.scope === 'chat' ? chat : global)[key] = value
    }
    const result = await save.run('variables', { chat, global }, baseHash)
    if (result !== null) setBaseHash(result.view.variablesHash)
  }

  return (
    <div className="bd-rp-edit">
      <div className="bd-rp-edit__head">
        <div>
          <h3>编辑变量</h3>
          <p>局部与全局变量分开保存；值是 JSON，文本要带引号。保存会整体替换变量文件，旧文件先备份。</p>
        </div>
        <EditorActions saving={save.saving} onCancel={onCancel} onSave={submit} />
      </div>
      <SaveNotice state={save.state} />
      {localError !== null ? <p className="bd-rp-save bd-rp-save--error" role="alert">{localError}</p> : null}
      <div className="bd-rp-var-editor">
        {rows.length === 0 ? <p className="bd-inline-empty">还没有变量；可以新增局部或全局变量。</p> : null}
        {rows.map((row, index) => (
          <div className="bd-rp-var-row" key={index}>
            <select
              className="bd-input"
              aria-label={`变量 ${index + 1} 作用域`}
              value={row.scope}
              onChange={(event) => update(index, { scope: event.target.value === 'global' ? 'global' : 'chat' })}
            >
              <option value="chat">局部</option>
              <option value="global">全局</option>
            </select>
            <input
              className="bd-input"
              aria-label={`变量 ${index + 1} 键`}
              value={row.key}
              placeholder="键，例如 hp"
              onChange={(event) => update(index, { key: event.target.value })}
            />
            <textarea
              className="bd-input bd-rp-var-row__value"
              aria-label={`变量 ${index + 1} 值`}
              value={row.value}
              rows={2}
              spellCheck={false}
              onChange={(event) => update(index, { value: event.target.value })}
            />
            <button type="button" className="bd-btn bd-btn--sm" onClick={() => setRows((current) => current.filter((_, at) => at !== index))}>
              删除
            </button>
          </div>
        ))}
      </div>
      <div className="bd-rp-edit__add">
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => add('chat')} disabled={save.saving}>+ 局部变量</button>
        <button type="button" className="bd-btn bd-btn--sm" onClick={() => add('global')} disabled={save.saving}>+ 全局变量</button>
      </div>
    </div>
  )
}

interface VariableRow {
  scope: 'chat' | 'global'
  key: string
  value: string
}

function variableRows(view: BotRoleplayView): VariableRow[] {
  const rows: VariableRow[] = []
  for (const [key, value] of Object.entries(view.variables.chat)) {
    rows.push({ scope: 'chat', key, value: JSON.stringify(value, null, 2) ?? 'null' })
  }
  for (const [key, value] of Object.entries(view.variables.global)) {
    rows.push({ scope: 'global', key, value: JSON.stringify(value, null, 2) ?? 'null' })
  }
  return rows
}

export function MemoryEditor({
  botId,
  view,
  onSaved,
}: {
  botId: string
  view: BotRoleplayView
  onSaved: (result: BotRoleplaySaveResult) => void
}) {
  const save = useRoleplaySave(botId, onSaved)
  const [baseHash, setBaseHash] = useState(view.memoryHash)
  const [text, setText] = useState('')
  const [importance, setImportance] = useState('50')
  const [tags, setTags] = useState('')
  const [localError, setLocalError] = useState<string | null>(null)
  const [editingId, setEditingId] = useState<string | null>(null)
  const [editText, setEditText] = useState('')
  const [editImportance, setEditImportance] = useState('50')
  const [editTags, setEditTags] = useState('')
  const [pendingDelete, setPendingDelete] = useState<string | null>(null)

  async function addMemory() {
    if (text.trim() === '') {
      setLocalError('记忆正文不能为空。')
      return
    }
    const level = importanceValue(importance)
    if (level === null) {
      setLocalError('重要性必须是 1–100 的整数。')
      return
    }
    const result = await save.run(
      'memory',
      { action: 'add', text: text.trim(), importance: level, tags: splitTags(tags) },
      baseHash,
    )
    if (result !== null) {
      setBaseHash(result.view.memoryHash)
      setText('')
      setImportance('50')
      setTags('')
      setLocalError(null)
    }
  }

  function beginEdit(record: BotRoleplayView['memories'][number]) {
    setEditingId(record.id)
    setEditText(record.text)
    setEditImportance(String(record.importance))
    setEditTags(record.tags.join(', '))
    setLocalError(null)
  }

  async function updateMemory(id: string) {
    if (editText.trim() === '') {
      setLocalError('记忆正文不能为空。')
      return
    }
    const level = importanceValue(editImportance)
    if (level === null) {
      setLocalError('重要性必须是 1–100 的整数。')
      return
    }
    const result = await save.run(
      'memory',
      { action: 'update', id, text: editText.trim(), importance: level, tags: splitTags(editTags) },
      baseHash,
    )
    if (result !== null) {
      setBaseHash(result.view.memoryHash)
      setEditingId(null)
    }
  }

  async function deleteMemory(id: string) {
    const result = await save.run('memory', { action: 'delete', id }, baseHash)
    if (result !== null) {
      setBaseHash(result.view.memoryHash)
      setPendingDelete(null)
    }
  }

  return (
    <div className="bd-rp-memory-editor">
      <section className="bd-rp-edit">
        <div className="bd-rp-edit__head">
          <div>
            <h3>新增长期记忆</h3>
            <p>直接写当前 Bot 的 <code>.hbot/roleplay/&lt;botId&gt;/memory.json</code>；旧文件先备份。</p>
          </div>
          <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" disabled={save.saving} onClick={() => void addMemory()}>
            <BotDeckIcon name="plus" size={12} />
            写入记忆
          </button>
        </div>
        <SaveNotice state={save.state} />
        {localError !== null ? <p className="bd-rp-save bd-rp-save--error" role="alert">{localError}</p> : null}
        <Field label="正文" value={text} onChange={setText} rows={3} />
        <div className="bd-rp-edit__grid">
          <Field label="重要性 1–100" value={importance} onChange={setImportance} />
          <Field label="标签" value={tags} onChange={setTags} hint="用逗号分隔" />
        </div>
      </section>

      <div className="bd-rp-memory-list">
        <p className="bd-rp-hint">
          显示最近 {view.memories.length} 条 / 共 {view.memoryCount} 条；更新不会丢掉创建时间。
        </p>
        {view.memories.map((record) => (
          <article className="bd-roleplay__memory" key={record.id}>
            <header>
              <span className="bd-chip">重要性 {record.importance}</span>
              <time dateTime={safeIso(record.updatedAtMs)}>{formatClock(record.updatedAtMs)}</time>
              <div className="bd-rp-row-actions">
                {editingId === record.id ? null : (
                  <button type="button" className="bd-btn bd-btn--sm" onClick={() => beginEdit(record)} disabled={save.saving}>
                    编辑
                  </button>
                )}
                {pendingDelete === record.id ? (
                  <>
                    <button type="button" className="bd-btn bd-btn--sm bd-rp-danger" onClick={() => void deleteMemory(record.id)} disabled={save.saving}>
                      确认删除
                    </button>
                    <button type="button" className="bd-btn bd-btn--sm" onClick={() => setPendingDelete(null)}>取消</button>
                  </>
                ) : (
                  <button type="button" className="bd-btn bd-btn--sm" onClick={() => setPendingDelete(record.id)} disabled={save.saving}>
                    删除
                  </button>
                )}
              </div>
            </header>
            {editingId === record.id ? (
              <div className="bd-rp-memory-edit">
                <Field label="正文" value={editText} onChange={setEditText} rows={3} />
                <div className="bd-rp-edit__grid">
                  <Field label="重要性 1–100" value={editImportance} onChange={setEditImportance} />
                  <Field label="标签" value={editTags} onChange={setEditTags} hint="用逗号分隔" />
                </div>
                <div className="bd-rp-edit__add">
                  <button type="button" className="bd-btn bd-btn--primary bd-btn--sm" disabled={save.saving} onClick={() => void updateMemory(record.id)}>
                    保存这条
                  </button>
                  <button type="button" className="bd-btn bd-btn--sm" onClick={() => setEditingId(null)} disabled={save.saving}>取消</button>
                </div>
              </div>
            ) : (
              <>
                <p>{record.text}</p>
                {record.tags.length > 0 ? (
                  <div className="bd-roleplay__chips">
                    {record.tags.map((tag) => <span key={tag} className="bd-chip">{tag}</span>)}
                  </div>
                ) : null}
              </>
            )}
          </article>
        ))}
      </div>
    </div>
  )
}

export function BackupsPanel({
  botId,
  reloadKey,
  onRestored,
}: {
  botId: string
  reloadKey: number
  onRestored: (result: BotRoleplaySaveResult) => void
}) {
  const [backups, setBackups] = useState<BotRoleplayBackupView[]>([])
  const [root, setRoot] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [pending, setPending] = useState<string | null>(null)
  const [restoring, setRestoring] = useState(false)

  useEffect(() => {
    if (botId === '') return
    let active = true
    setLoading(true)
    setError(null)
    void listBotRoleplayBackups(botId)
      .then((list) => {
        if (!active) return
        setBackups(list.backups)
        setRoot(list.backupRoot)
      })
      .catch((cause: unknown) => {
        if (active) setError(errorMessage(cause))
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [botId, reloadKey])

  async function confirmRestore(id: string) {
    if (restoring) return
    setRestoring(true)
    setError(null)
    try {
      const result = await restoreBotRoleplay(botId, id)
      onRestored(result)
      setPending(null)
    } catch (cause: unknown) {
      setError(errorMessage(cause))
    } finally {
      setRestoring(false)
    }
  }

  return (
    <section className="bd-rp-backups">
      <header>
        <div>
          <h3>写前备份</h3>
          <p>{loading ? '读取中…' : root || '备份目录'}</p>
        </div>
        <span className="bd-chip">{backups.length} 份</span>
      </header>
      {error !== null ? <p className="bd-rp-save bd-rp-save--error" role="alert">{error}</p> : null}
      {!loading && backups.length === 0 ? (
        <p className="bd-rp-hint">还没有写前备份。第一次覆盖已有角色卡、配置、变量或记忆时会出现。</p>
      ) : null}
      {backups.slice(0, 5).map((backup) => (
        <div className="bd-rp-backup-row" key={backup.id}>
          <div>
            <strong>{sectionLabel(backup.section)}</strong>
            <span>{formatClock(backup.createdAtMs)}</span>
            <small>{backup.files.join('、') || '空快照'}</small>
          </div>
          {pending === backup.id ? (
            <div className="bd-rp-row-actions">
              <button type="button" className="bd-btn bd-btn--sm bd-rp-danger" disabled={restoring} onClick={() => void confirmRestore(backup.id)}>
                {restoring ? '恢复中…' : '确认恢复'}
              </button>
              <button type="button" className="bd-btn bd-btn--sm" disabled={restoring} onClick={() => setPending(null)}>取消</button>
            </div>
          ) : (
            <button type="button" className="bd-btn bd-btn--sm" disabled={restoring} onClick={() => setPending(backup.id)}>
              恢复
            </button>
          )}
        </div>
      ))}
      <p className="bd-rp-hint">恢复会覆盖当前同名文件；Bot 运行中会被拒绝，先停止再恢复。</p>
    </section>
  )
}

function splitTags(text: string): string[] {
  return text.split(',').map((tag) => tag.trim()).filter((tag) => tag !== '')
}

function splitGreetings(text: string): string[] {
  return text.split(/\n-{3,}\n/).map((greeting) => greeting.trim()).filter((greeting) => greeting !== '')
}

function sameList(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((value, index) => value === right[index])
}

function importanceValue(text: string): number | null {
  const value = Number(text)
  return Number.isInteger(value) && value >= 1 && value <= 100 ? value : null
}

function sectionLabel(section: string): string {
  switch (section) {
    case 'card': return '角色卡'
    case 'config': return '编译设置'
    case 'variables': return '变量'
    case 'memory': return '记忆'
    case 'world': return '世界书'
    case 'restore': return '恢复前快照'
    default: return section
  }
}

function safeIso(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return ''
  return new Date(ms).toISOString()
}

function formatClock(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return '—'
  const date = new Date(ms)
  const pad = (value: number) => String(value).padStart(2, '0')
  return `${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}`
}
