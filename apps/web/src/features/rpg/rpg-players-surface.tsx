/**
 * 玩家数据：Bot 工坊里的 RPG 运营面。
 *
 * 数据来自 `bot_kv` 的 `rpg:profile:` / `rpg:session:` 前缀，通过核心的
 * `bot_kv_list` 只读快照读取；不另起本地服务，也不在 UI 直接写 SQLite。
 * 唯一写操作是“清理对局”：只删该玩家明确列出的 `rpg:session:` 键，档案不动；
 * 删档仍走聊天命令 `/勇者 删除存档`。
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { errorMessage } from '../../lib/format'
import { clearPlayerSessions, listBotKv } from '../../lib/hub-api'
import type { BotKvSnapshotView } from '../../lib/ipc'
import '../../styles/rpg-players.css'

const PROFILE_PREFIX = 'rpg:profile:'
const SESSION_PREFIX = 'rpg:session:'
const KV_PREFIX = 'rpg:'

type Metric = 'level' | 'exp' | 'gold' | 'boss' | 'updated'

interface RpgProfile {
  name: string
  classId: string
  level: number
  exp: number
  hp: number
  maxHp: number
  mp: number
  maxMp: number
  atk: number
  def: number
  gold: number
  potions: number
  weapon: string
  forestKills: number
  caveKills: number
  bossDefeated: boolean
  defeated: boolean
  createdAt: number
  updatedAt: number
}

interface RpgBattle {
  enemyId: string
  hp: number
  maxHp: number
  round: number
  log: string
}

interface RpgSession {
  key: string
  conversationId: string
  senderId: string
  scene: string
  battle: RpgBattle | null
  lastMessageId: string
  lastAction: string
  lastActionAt: number
  expiresAt: number | null
  expired: boolean
}

interface RpgPlayer {
  senderId: string
  profile: RpgProfile
  sessions: RpgSession[]
  latest: RpgSession | null
}

const CLASS_LABEL: Record<string, string> = {
  warrior: '战士',
  mage: '法师',
  ranger: '游侠',
}

const SCENE_LABEL: Record<string, string> = {
  village: '山村',
  forest: '黑松林',
  cave: '洞窟',
  boss: '祭坛',
  victory: '黎明',
  defeat: '败北',
}

const METRIC_LABEL: Record<Metric, string> = {
  level: '等级',
  exp: '经验',
  gold: '金币',
  boss: 'Boss',
  updated: '最近活跃',
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null
}

function numberValue(value: unknown, fallback = 0): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback
}

function stringValue(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function boolValue(value: unknown): boolean {
  return value === true
}

function parseProfile(raw: string): RpgProfile | null {
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  const value = record(parsed)
  if (value === null) return null
  return {
    name: stringValue(value.name, '未命名勇者'),
    classId: stringValue(value.classId, 'warrior'),
    level: numberValue(value.level, 1),
    exp: numberValue(value.exp),
    hp: numberValue(value.hp),
    maxHp: numberValue(value.maxHp, 1),
    mp: numberValue(value.mp),
    maxMp: numberValue(value.maxMp),
    atk: numberValue(value.atk),
    def: numberValue(value.def),
    gold: numberValue(value.gold),
    potions: numberValue(value.potions),
    weapon: stringValue(value.weapon, '赤手空拳'),
    forestKills: numberValue(value.forestKills),
    caveKills: numberValue(value.caveKills),
    bossDefeated: boolValue(value.bossDefeated),
    defeated: boolValue(value.defeated) || numberValue(value.hp) <= 0,
    createdAt: numberValue(value.createdAt),
    updatedAt: numberValue(value.updatedAt),
  }
}

function parseBattle(value: unknown): RpgBattle | null {
  const battle = record(value)
  if (battle === null) return null
  return {
    enemyId: stringValue(battle.enemyId, 'unknown'),
    hp: numberValue(battle.hp),
    maxHp: numberValue(battle.maxHp, 1),
    round: numberValue(battle.round, 1),
    log: stringValue(battle.log),
  }
}

function parseSession(
  raw: string,
  key: string,
  conversationId: string,
  senderId: string,
  expiresAt: number | null,
  now: number,
): RpgSession | null {
  let parsed: unknown
  try {
    parsed = JSON.parse(raw)
  } catch {
    return null
  }
  const value = record(parsed)
  if (value === null) return null
  return {
    key,
    conversationId,
    senderId,
    scene: stringValue(value.scene, 'village'),
    battle: parseBattle(value.battle),
    lastMessageId: stringValue(value.lastMessageId),
    lastAction: stringValue(value.lastAction),
    lastActionAt: numberValue(value.lastActionAt),
    expiresAt,
    expired: expiresAt !== null && expiresAt <= now,
  }
}

function splitSessionKey(key: string): { conversationId: string; senderId: string } | null {
  const rest = key.slice(SESSION_PREFIX.length)
  const cut = rest.lastIndexOf(':')
  if (cut <= 0 || cut >= rest.length - 1) return null
  return { conversationId: rest.slice(0, cut), senderId: rest.slice(cut + 1) }
}

function buildPlayers(snapshot: BotKvSnapshotView | null, now: number): RpgPlayer[] {
  if (snapshot === null) return []
  const profiles = new Map<string, RpgProfile>()
  const sessions = new Map<string, RpgSession[]>()

  for (const entry of snapshot.entries) {
    if (entry.key.startsWith(PROFILE_PREFIX)) {
      const senderId = entry.key.slice(PROFILE_PREFIX.length)
      if (senderId.length === 0) continue
      const profile = parseProfile(entry.valueJson)
      if (profile === null) continue
      profiles.set(senderId, profile)
      continue
    }
    if (entry.key.startsWith(SESSION_PREFIX)) {
      const split = splitSessionKey(entry.key)
      if (split === null) continue
      const session = parseSession(
        entry.valueJson,
        entry.key,
        split.conversationId,
        split.senderId,
        entry.expiresAt,
        now,
      )
      if (session === null) continue
      const list = sessions.get(split.senderId) ?? []
      list.push(session)
      sessions.set(split.senderId, list)
    }
  }

  return [...profiles.entries()].map(([senderId, profile]) => {
    const own = (sessions.get(senderId) ?? []).sort(
      (left, right) => right.lastActionAt - left.lastActionAt,
    )
    return {
      senderId,
      profile,
      sessions: own,
      latest: own.find((session) => !session.expired) ?? own[0] ?? null,
    }
  })
}

function stageOf(profile: RpgProfile): { label: string; percent: number } {
  if (profile.bossDefeated) return { label: '已通关', percent: 100 }
  if (profile.caveKills >= 2) return { label: 'Boss 前', percent: 82 }
  if (profile.forestKills >= 2) return { label: '洞窟', percent: 55 }
  return { label: '树林', percent: Math.min(45, 15 + profile.forestKills * 15) }
}

function classLabel(classId: string): string {
  return CLASS_LABEL[classId] ?? classId
}

function sceneLabel(scene: string): string {
  return SCENE_LABEL[scene] ?? scene
}

function timeLabel(value: number): string {
  if (value <= 0) return '—'
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? '—' : date.toLocaleString()
}

function shortId(value: string): string {
  return value.length <= 14 ? value : `${value.slice(0, 10)}…`
}

function activeSession(player: RpgPlayer): RpgSession | null {
  return player.sessions.find((session) => !session.expired) ?? null
}

function csvCell(value: string | number | boolean): string {
  const text = String(value)
  return /[",\r\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text
}

function downloadCsv(players: RpgPlayer[]): void {
  const header = [
    '玩家',
    '发送者ID',
    '职业',
    '等级',
    '经验',
    '金币',
    '药水',
    '武器',
    '树林击杀',
    '洞窟击杀',
    'Boss',
    '阵亡',
    '活跃对局',
    '最近场景',
    '最近活跃',
  ]
  const rows = players.map((player) => {
    const profile = player.profile
    const session = activeSession(player) ?? player.latest
    return [
      profile.name,
      player.senderId,
      classLabel(profile.classId),
      profile.level,
      profile.exp,
      profile.gold,
      profile.potions,
      profile.weapon,
      profile.forestKills,
      profile.caveKills,
      profile.bossDefeated ? '已击败' : '未击败',
      profile.defeated ? '是' : '否',
      player.sessions.filter((item) => !item.expired).length,
      session === null ? '—' : sceneLabel(session.scene),
      timeLabel(session?.lastActionAt ?? profile.updatedAt),
    ]
  })
  const text = [header, ...rows]
    .map((row) => row.map((cell) => csvCell(cell)).join(','))
    .join('\r\n')
  const blob = new Blob([`\uFEFF${text}`], { type: 'text/csv;charset=utf-8' })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = 'hbot-rpg-players.csv'
  link.click()
  URL.revokeObjectURL(url)
}

function Stat({ label, value, note }: { label: string; value: string; note: string }) {
  return (
    <div className="rpg-stat">
      <span>{label}</span>
      <b>{value}</b>
      <small>{note}</small>
    </div>
  )
}

function Detail({
  player,
  clearing,
  onClearSessions,
}: {
  player: RpgPlayer
  clearing: boolean
  onClearSessions: () => void
}) {
  const profile = player.profile
  const session = activeSession(player) ?? player.latest
  const stage = stageOf(profile)
  return (
    <aside className="rpg-detail" data-testid="rpg-player-detail">
      <header className="rpg-detail__head">
        <span className="rpg-avatar">
          <BotDeckIcon name="users" size={18} />
        </span>
        <div>
          <h3>{profile.name}</h3>
          <p>
            {classLabel(profile.classId)} · Lv.{profile.level} · {shortId(player.senderId)}
          </p>
        </div>
        {profile.defeated ? <span className="rpg-badge rpg-badge--bad">已阵亡</span> : null}
      </header>

      <div className="rpg-vitals">
        <div>
          <span>HP</span>
          <b>
            {profile.hp}/{profile.maxHp}
          </b>
          <span className="rpg-bar">
            <i style={{ width: `${Math.max(0, Math.min(100, (profile.hp / profile.maxHp) * 100))}%` }} />
          </span>
        </div>
        <div>
          <span>MP</span>
          <b>
            {profile.mp}/{profile.maxMp}
          </b>
          <span className="rpg-bar">
            <i style={{ width: `${Math.max(0, Math.min(100, (profile.mp / profile.maxMp) * 100))}%` }} />
          </span>
        </div>
        <div>
          <span>任务</span>
          <b>{stage.label}</b>
          <span className="rpg-bar">
            <i style={{ width: `${stage.percent}%` }} />
          </span>
        </div>
      </div>

      <dl className="rpg-facts">
        <div>
          <dt>金币</dt>
          <dd>{profile.gold}</dd>
        </div>
        <div>
          <dt>经验</dt>
          <dd>{profile.exp}</dd>
        </div>
        <div>
          <dt>攻击 / 防御</dt>
          <dd>
            {profile.atk} / {profile.def}
          </dd>
        </div>
        <div>
          <dt>武器</dt>
          <dd title={profile.weapon}>{profile.weapon}</dd>
        </div>
        <div>
          <dt>药水</dt>
          <dd>{profile.potions}</dd>
        </div>
        <div>
          <dt>击杀</dt>
          <dd>
            树林 {profile.forestKills} · 洞窟 {profile.caveKills}
          </dd>
        </div>
        <div>
          <dt>Boss</dt>
          <dd>{profile.bossDefeated ? '已击败' : '未击败'}</dd>
        </div>
        <div>
          <dt>建档</dt>
          <dd>{timeLabel(profile.createdAt)}</dd>
        </div>
      </dl>

      <section className="rpg-session">
        <header>
          <div>
            <h4>当前对局</h4>
            <p>{session === null ? '没有对局记录' : `场景 ${sceneLabel(session.scene)}`}</p>
          </div>
          <div className="rpg-session__actions">
            {session !== null ? (
              <span className={session.expired ? 'rpg-badge' : 'rpg-badge rpg-badge--ok'}>
                {session.expired ? '已过期' : '活跃'}
              </span>
            ) : null}
            {player.sessions.length === 0 ? null : (
              <button
                type="button"
                className="bd-btn bd-btn--sm"
                disabled={clearing}
                onClick={onClearSessions}
              >
                {clearing ? '清理中…' : '清理对局'}
              </button>
            )}
          </div>
        </header>
        {player.sessions.length === 0 ? null : (
          <p className="rpg-muted">
            清理会删除该玩家全部 {player.sessions.length} 条对局记录（含过期），
            等级、金币和档案都保留。
          </p>
        )}
        {session === null ? null : (
          <>
            {session.battle === null ? (
              <p className="rpg-muted">当前不在战斗中。</p>
            ) : (
              <div className="rpg-battle">
                <b>{session.battle.enemyId}</b>
                <span>
                  HP {session.battle.hp}/{session.battle.maxHp} · 第 {session.battle.round} 回合
                </span>
                <small>{session.battle.log || '没有战斗日志'}</small>
              </div>
            )}
            <p className="rpg-muted">
              会话 {shortId(session.conversationId)} · 最近动作 {session.lastAction || '—'} ·{' '}
              {timeLabel(session.lastActionAt)}
            </p>
            {session.expiresAt === null ? null : (
              <p className="rpg-muted">到期 {timeLabel(session.expiresAt)}</p>
            )}
          </>
        )}
      </section>

      {player.sessions.length > 1 ? (
        <section className="rpg-sessions">
          <h4>全部对局</h4>
          <ul>
            {player.sessions.slice(0, 6).map((item) => (
              <li key={item.key}>
                <span>{sceneLabel(item.scene)}</span>
                <small>
                  {shortId(item.conversationId)} · {timeLabel(item.lastActionAt)}
                </small>
                {item.expired ? <em>过期</em> : null}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </aside>
  )
}

export function RpgPlayersSurface({
  botId,
  botName,
  onOpenCode,
}: {
  botId: string
  botName: string
  onOpenCode?: (path?: string) => void
}) {
  const [snapshot, setSnapshot] = useState<BotKvSnapshotView | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [actionError, setActionError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [clearingId, setClearingId] = useState<string | null>(null)
  const [query, setQuery] = useState('')
  const [metric, setMetric] = useState<Metric>('level')
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [now, setNow] = useState(() => Date.now())
  // 20 秒自动刷新 + 切 Bot：旧请求晚到时不能盖掉新 Bot 的快照。
  const seq = useRef(0)

  const refresh = useCallback(async () => {
    const mine = ++seq.current
    if (botId.length === 0) {
      setSnapshot(null)
      setError(null)
      setLoading(false)
      return
    }
    setLoading(true)
    try {
      const next = await listBotKv(botId, KV_PREFIX, 20_000)
      if (seq.current !== mine) return
      setSnapshot(next)
      setError(null)
      setNow(Date.now())
    } catch (reason) {
      if (seq.current !== mine) return
      setError(errorMessage(reason))
    } finally {
      if (seq.current === mine) setLoading(false)
    }
  }, [botId])

  useEffect(() => {
    setSelectedId(null)
    setQuery('')
    setActionError(null)
    setNotice(null)
    // 切 Bot 先清旧快照：失败时也不会把上一个 Bot 的玩家留在页面上。
    setSnapshot(null)
    setError(null)
    void refresh()
    const timer = window.setInterval(() => void refresh(), 20_000)
    return () => window.clearInterval(timer)
  }, [refresh])

  const clearSessions = useCallback(
    async (player: RpgPlayer) => {
      const keys = player.sessions.map((session) => session.key)
      if (keys.length === 0) return
      const confirmed = window.confirm(
        `清理「${player.profile.name}」的 ${keys.length} 条对局记录？\n` +
          '只删除对局，等级、金币和档案都会保留。',
      )
      if (!confirmed) return
      setClearingId(player.senderId)
      setActionError(null)
      setNotice(null)
      try {
        const result = await clearPlayerSessions(botId, player.senderId, keys)
        setNotice(`已清理「${player.profile.name}」的 ${result.cleared} 条对局。`)
        await refresh()
      } catch (reason) {
        setActionError(errorMessage(reason))
      } finally {
        setClearingId(null)
      }
    },
    [botId, refresh],
  )

  const players = useMemo(() => buildPlayers(snapshot, now), [snapshot, now])
  const totals = useMemo(() => {
    const active = players.filter((player) => activeSession(player) !== null).length
    const gold = players.reduce((sum, player) => sum + player.profile.gold, 0)
    const bosses = players.filter((player) => player.profile.bossDefeated).length
    const defeated = players.filter((player) => player.profile.defeated).length
    const today = players.filter((player) => {
      const stamp = player.latest?.lastActionAt ?? player.profile.updatedAt
      return stamp > 0 && Date.now() - stamp < 86_400_000
    }).length
    return { active, gold, bosses, defeated, today }
  }, [players])

  const visible = useMemo(() => {
    const keyword = query.trim().toLowerCase()
    const filtered = keyword.length === 0
      ? players
      : players.filter((player) => {
          const profile = player.profile
          return (
            profile.name.toLowerCase().includes(keyword) ||
            player.senderId.toLowerCase().includes(keyword) ||
            classLabel(profile.classId).toLowerCase().includes(keyword) ||
            profile.weapon.toLowerCase().includes(keyword)
          )
        })
    return [...filtered].sort((left, right) => {
      if (metric === 'level') return right.profile.level - left.profile.level || right.profile.exp - left.profile.exp
      if (metric === 'exp') return right.profile.exp - left.profile.exp
      if (metric === 'gold') return right.profile.gold - left.profile.gold
      if (metric === 'boss') {
        return Number(right.profile.bossDefeated) - Number(left.profile.bossDefeated) ||
          right.profile.caveKills - left.profile.caveKills
      }
      return (right.latest?.lastActionAt ?? right.profile.updatedAt) -
        (left.latest?.lastActionAt ?? left.profile.updatedAt)
    })
  }, [players, query, metric])

  const selected = players.find((player) => player.senderId === selectedId) ?? null

  return (
    <div className="rpg-surface" data-testid="rpg-players-surface">
      <header className="rpg-head">
        <div>
          <span className="bd-eyebrow">
            <BotDeckIcon name="users" size={13} />
            PLAYER DATA · OPS
          </span>
          <h2>玩家数据</h2>
          <p>
            {botId.length === 0
              ? '先选择一个 Bot；这个面直接读当前项目 `.hbot/hbot.db` 的 `bot_kv`。'
              : `${botName} · 来自 rpg:profile / rpg:session；可清理卡住的对局，删档仍用 /勇者 删除存档。`}
          </p>
        </div>
        <div className="rpg-head__actions">
          {snapshot?.truncated ? <span className="rpg-badge rpg-badge--warn">结果已截断</span> : null}
          <button type="button" className="bd-btn bd-btn--sm" disabled={loading || botId.length === 0} onClick={() => void refresh()}>
            {loading ? '读取中…' : '刷新'}
          </button>
        </div>
      </header>

      {error !== null ? <p className="bd-form-error">{error}</p> : null}
      {actionError !== null ? (
        <p className="bd-form-error" role="alert">
          {actionError}
        </p>
      ) : null}
      {notice !== null ? (
        <p className="bd-inline-note" role="status">
          {notice}
        </p>
      ) : null}

      {botId.length === 0 ? (
        <section className="rpg-board">
          <div className="rpg-empty">
            <b>这个项目还没有 Bot</b>
            <p>玩家数据来自 bot_kv，必须先有一个 Bot 并启动过。先在项目根 bots.json 登记。</p>
            {onOpenCode ? (
              <button type="button" className="bd-btn bd-btn--sm" onClick={() => onOpenCode('bots.json')}>
                打开 bots.json
              </button>
            ) : null}
          </div>
        </section>
      ) : (
        <>
          <div className="rpg-kpis">
            <Stat label="玩家" value={String(players.length)} note={`今日活跃 ${totals.today}`} />
            <Stat label="活跃对局" value={String(totals.active)} note="session 未过期" />
            <Stat label="金币" value={String(totals.gold)} note="所有档案合计" />
            <Stat label="Boss" value={String(totals.bosses)} note="已击败人数" />
            <Stat label="阵亡" value={String(totals.defeated)} note="等待复活" />
          </div>

          <section className="rpg-board">
            <div className="rpg-toolbar">
              <label className="rpg-search">
                <BotDeckIcon name="search" size={14} />
                <input
                  value={query}
                  placeholder="搜索名字、ID、职业或武器"
                  onChange={(event) => setQuery(event.target.value)}
                />
              </label>
              <div className="rpg-segments" role="group" aria-label="排序方式">
                {(Object.keys(METRIC_LABEL) as Metric[]).map((key) => (
                  <button key={key} type="button" data-active={metric === key} onClick={() => setMetric(key)}>
                    {METRIC_LABEL[key]}
                  </button>
                ))}
              </div>
              <button
                type="button"
                className="bd-btn bd-btn--sm"
                disabled={visible.length === 0}
                onClick={() => downloadCsv(visible)}
              >
                导出 CSV
              </button>
            </div>

            {loading && snapshot === null ? (
              <p className="rpg-empty">正在读取玩家档案…</p>
            ) : players.length === 0 ? (
              <div className="rpg-empty">
                <b>这个 Bot 还没有 RPG 档案。</b>
                <p>在 QQ 里发一条 <code>/勇者</code> 创建角色，数据会写进当前项目的 <code>.hbot/hbot.db</code>，这里马上能看到。</p>
                <code>/勇者 职业 战士</code>
                <code>/勇者 战绩</code>
              </div>
            ) : (
              <div className="rpg-layout">
                <div className="rpg-table-wrap">
                  <table className="rpg-table">
                    <thead>
                      <tr>
                        <th>#</th>
                        <th>玩家</th>
                        <th>职业 / 等级</th>
                        <th>经验</th>
                        <th>金币</th>
                        <th>任务</th>
                        <th>对局</th>
                        <th>最近</th>
                      </tr>
                    </thead>
                    <tbody>
                      {visible.map((player, index) => {
                        const profile = player.profile
                        const stage = stageOf(profile)
                        const session = activeSession(player)
                        return (
                          <tr
                            key={player.senderId}
                            data-selected={selectedId === player.senderId}
                            onClick={() => setSelectedId(player.senderId)}
                          >
                            <td>{index + 1}</td>
                            <td>
                              <b>{profile.name}</b>
                              <small>{shortId(player.senderId)}</small>
                            </td>
                            <td>
                              <b>{classLabel(profile.classId)}</b>
                              <small>Lv.{profile.level}</small>
                            </td>
                            <td>{profile.exp}</td>
                            <td>{profile.gold}</td>
                            <td>
                              <span className="rpg-progress">
                                <i style={{ width: `${stage.percent}%` }} />
                              </span>
                              <small>{stage.label}</small>
                            </td>
                            <td>
                              {session === null ? (
                                <span className="rpg-muted">无</span>
                              ) : (
                                <>
                                  <b>{sceneLabel(session.scene)}</b>
                                  <small>{session.battle === null ? '探索中' : `第 ${session.battle.round} 回合`}</small>
                                </>
                              )}
                            </td>
                            <td>{timeLabel(session?.lastActionAt ?? profile.updatedAt)}</td>
                          </tr>
                        )
                      })}
                    </tbody>
                  </table>
                  {visible.length === 0 ? <p className="rpg-empty rpg-empty--inline">没有匹配的玩家。</p> : null}
                </div>
                {selected === null ? (
                  <aside className="rpg-detail rpg-detail--hint">
                    <BotDeckIcon name="users" size={22} />
                    <b>选一个玩家</b>
                    <p>点表格里的任意一行，查看 HP / MP、任务进度和当前对局。</p>
                  </aside>
                ) : (
                  <Detail
                    player={selected}
                    clearing={clearingId === selected.senderId}
                    onClearSessions={() => void clearSessions(selected)}
                  />
                )}
              </div>
            )}
          </section>
        </>
      )}
    </div>
  )
}
