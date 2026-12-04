// @vitest-environment jsdom
/**
 * 玩家数据面的最小回归：只读快照 → 排行榜 → 详情，不碰真实数据库。
 *
 * 数据形状刻意用 qq-community-test 的 `rpg:profile` / `rpg:session`，
 * 防止 UI 把 key 前缀、camelCase 字段或过期语义写错。
 */

import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { BotKvSnapshotView } from '../../lib/ipc'
import { clearPlayerSessions, listBotKv } from '../../lib/hub-api'
import { RpgPlayersSurface } from './rpg-players-surface'

vi.mock('../../lib/hub-api', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../lib/hub-api')>()
  return {
    ...actual,
    listBotKv: vi.fn(),
    clearPlayerSessions: vi.fn(),
  }
})

const NOW = Date.now()
const PROFILES = [
  {
    key: 'rpg:profile:u-ranger',
    valueJson: JSON.stringify({
      name: '雾林游侠',
      classId: 'ranger',
      level: 4,
      exp: 36,
      hp: 18,
      maxHp: 20,
      mp: 5,
      maxMp: 6,
      atk: 7,
      def: 3,
      gold: 88,
      potions: 2,
      weapon: '榆木长弓',
      forestKills: 2,
      caveKills: 1,
      bossDefeated: false,
      defeated: false,
      createdAt: NOW - 86_400_000 * 9,
      updatedAt: NOW - 3_600_000,
    }),
    updatedAt: NOW - 3_600_000,
    expiresAt: null,
  },
  {
    key: 'rpg:profile:u-mage',
    valueJson: JSON.stringify({
      name: '灰烬法师',
      classId: 'mage',
      level: 3,
      exp: 24,
      hp: 12,
      maxHp: 18,
      mp: 7,
      maxMp: 10,
      atk: 5,
      def: 2,
      gold: 42,
      potions: 1,
      weapon: '焦木法杖',
      forestKills: 1,
      caveKills: 0,
      bossDefeated: false,
      defeated: false,
      createdAt: NOW - 86_400_000 * 5,
      updatedAt: NOW - 7_200_000,
    }),
    updatedAt: NOW - 7_200_000,
    expiresAt: null,
  },
]

const SESSION = {
  key: 'rpg:session:local:default:u-ranger',
  valueJson: JSON.stringify({
    scene: 'cave',
    battle: { enemyId: 'bat', hp: 4, maxHp: 10, round: 2, log: '毒蝠扑下来' },
    lastAction: 'attack',
    lastActionAt: NOW - 3_600_000,
  }),
  updatedAt: NOW - 3_600_000,
  expiresAt: NOW + 21_600_000,
}

function snapshot(entries: BotKvSnapshotView['entries'] = [...PROFILES, SESSION]): BotKvSnapshotView {
  return { entries, truncated: false }
}

beforeEach(() => {
  vi.mocked(listBotKv).mockReset()
  vi.mocked(clearPlayerSessions).mockReset()
})

afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
})

describe('RpgPlayersSurface', () => {
  it('按等级排玩家，点行显示 HP/MP 与当前对局', async () => {
    vi.mocked(listBotKv).mockResolvedValue(snapshot())
    render(<RpgPlayersSurface botId="bot-1" botName="QQ 聊天助手" />)

    expect(await screen.findByText('雾林游侠')).toBeTruthy()
    const rows = screen.getAllByRole('row').slice(1)
    const first = rows.at(0)
    const second = rows.at(1)
    if (!first || !second) throw new Error('玩家表格少了行')
    expect(first.textContent).toContain('雾林游侠')
    expect(second.textContent).toContain('灰烬法师')
    expect(screen.getByText('2', { selector: '.rpg-stat b' })).toBeTruthy()

    fireEvent.click(first)
    expect(await screen.findByTestId('rpg-player-detail')).toBeTruthy()
    expect(screen.getByText('18/20')).toBeTruthy()
    expect(screen.getByText('5/6')).toBeTruthy()
    expect(screen.getAllByText(/第 2 回合/).length).toBeGreaterThan(0)
  })

  it('清理对局先确认，只传该玩家的 session key，并在成功后重新读取', async () => {
    vi.mocked(listBotKv).mockResolvedValue(snapshot())
    vi.mocked(clearPlayerSessions).mockResolvedValue({ cleared: 1 })
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(true)
    render(<RpgPlayersSurface botId="bot-1" botName="QQ 聊天助手" />)

    await screen.findByText('雾林游侠')
    fireEvent.click(screen.getAllByRole('row')[1] as HTMLElement)
    fireEvent.click(await screen.findByRole('button', { name: '清理对局' }))

    await waitFor(() =>
      expect(clearPlayerSessions).toHaveBeenCalledWith('bot-1', 'u-ranger', ['rpg:session:local:default:u-ranger']),
    )
    expect(confirm).toHaveBeenCalledWith(expect.stringContaining('只删除对局'))
    expect(await screen.findByText('已清理「雾林游侠」的 1 条对局。')).toBeTruthy()
    expect(listBotKv).toHaveBeenCalledTimes(2)
  })

  it('确认框取消时不发清理请求', async () => {
    vi.mocked(listBotKv).mockResolvedValue(snapshot())
    const confirm = vi.spyOn(window, 'confirm').mockReturnValue(false)
    render(<RpgPlayersSurface botId="bot-1" botName="QQ 聊天助手" />)

    await screen.findByText('雾林游侠')
    fireEvent.click(screen.getAllByRole('row')[1] as HTMLElement)
    fireEvent.click(await screen.findByRole('button', { name: '清理对局' }))

    expect(confirm).toHaveBeenCalledTimes(1)
    expect(clearPlayerSessions).not.toHaveBeenCalled()
  })

  it('搜索只留下匹配的玩家；清空搜索恢复', async () => {
    vi.mocked(listBotKv).mockResolvedValue(snapshot())
    render(<RpgPlayersSurface botId="bot-1" botName="QQ 聊天助手" />)
    await screen.findByText('雾林游侠')

    fireEvent.change(screen.getByPlaceholderText('搜索名字、ID、职业或武器'), {
      target: { value: '灰烬' },
    })
    expect(screen.queryByText('雾林游侠')).toBeNull()
    expect(screen.getByText('灰烬法师')).toBeTruthy()

    fireEvent.change(screen.getByPlaceholderText('搜索名字、ID、职业或武器'), {
      target: { value: '' },
    })
    expect(await screen.findByText('雾林游侠')).toBeTruthy()
  })

  it('没有档案时给聊天命令，不假装有数据', async () => {
    vi.mocked(listBotKv).mockResolvedValue(snapshot([]))
    render(<RpgPlayersSurface botId="bot-1" botName="QQ 聊天助手" />)

    await waitFor(() => expect(screen.getByText('这个 Bot 还没有 RPG 档案。')).toBeTruthy())
    expect(screen.getByText('/勇者 职业 战士')).toBeTruthy()
    expect(screen.getByText('/勇者 战绩')).toBeTruthy()
  })

  it('没有 Bot 时不画全 0 KPI，只给登记入口', () => {
    const onOpenCode = vi.fn()
    render(<RpgPlayersSurface botId="" botName="" onOpenCode={onOpenCode} />)

    expect(screen.getByText('这个项目还没有 Bot')).toBeTruthy()
    expect(screen.queryByText('活跃对局')).toBeNull()
    expect(listBotKv).not.toHaveBeenCalled()

    fireEvent.click(screen.getByRole('button', { name: '打开 bots.json' }))
    expect(onOpenCode).toHaveBeenCalledWith('bots.json')
  })

  it('切 Bot 后旧快照晚到，不覆盖新 Bot 的数据', async () => {
    let resolveA: (value: BotKvSnapshotView) => void = () => undefined
    let resolveB: (value: BotKvSnapshotView) => void = () => undefined
    const a = new Promise<BotKvSnapshotView>((resolve) => {
      resolveA = resolve
    })
    const b = new Promise<BotKvSnapshotView>((resolve) => {
      resolveB = resolve
    })
    vi.mocked(listBotKv).mockImplementation((id) => (id === 'bot-a' ? a : b))

    const { rerender } = render(<RpgPlayersSurface botId="bot-a" botName="A" />)
    rerender(<RpgPlayersSurface botId="bot-b" botName="B" />)
    await waitFor(() => expect(listBotKv).toHaveBeenCalledTimes(2))

    resolveB(snapshot([PROFILES[1] as BotKvSnapshotView['entries'][number]]))
    expect(await screen.findByText('灰烬法师')).toBeTruthy()

    resolveA(snapshot([PROFILES[0] as BotKvSnapshotView['entries'][number]]))
    await waitFor(() => expect(screen.queryByText('雾林游侠')).toBeNull())
    expect(screen.getByText('灰烬法师')).toBeTruthy()
  })
})
