/**
 * bots.json 渠道判据的回归测试。**口径是启动路径**（crates/hbot-rpc/src/app/runtime/config/reader.rs
 * 的 read_bot_config），不是展示路径 declared_bots —— 后者容错，用它判会让"界面 ✓、点启动
 * 报 -32002"重现。
 *
 * 最要紧的一条：旧实现读的是 ws 字段，而核心的字段表里只有 url。于是"写着 ws 的项目"在
 * 面板上显示了一个地址，点启动却报缺 url。这里把它钉死成 problem。
 */

import { describe, expect, it } from 'vitest'
import { BOT_PLATFORMS, channelCounts, parseChannels, type ChannelRow, type ChannelsParse } from './bots-file'

const ID = '2f3a4b5c-6d7e-4f80-9a1b-2c3d4e5f6a7b'

function fileOf(bots: unknown[]): Record<string, unknown> {
  return { bots }
}

function rowsOf(bots: unknown[]): ChannelRow[] {
  const parsed = parseChannels(JSON.stringify(fileOf(bots)))
  if (!parsed.ok) throw new Error('这份 bots.json 本该能读：' + parsed.reason)
  return parsed.rows
}

function rowOf(bot: Record<string, unknown>): ChannelRow {
  const rows = rowsOf([bot])
  const row = rows[0]
  if (row === undefined) throw new Error('没有行')
  return row
}

function oneBot(extra: Record<string, unknown> = {}): Record<string, unknown> {
  return { id: ID, url: 'ws://127.0.0.1:3001', ...extra }
}

describe('文件级：读不成就是 ok:false（不是"没有渠道"）', function () {
  it('合法文件给出 rows', function () {
    const parsed: ChannelsParse = parseChannels(JSON.stringify(fileOf([oneBot()])))
    expect(parsed.ok).toBe(true)
  })

  it('坏 JSON 给出人话', function () {
    const parsed = parseChannels('{ "bots": [')
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.reason).toContain('不是合法 JSON')
  })

  it('顶层是数组被拒（核心要 {"bots": [...]}）', function () {
    const parsed = parseChannels('[]')
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.reason).toContain('顶层必须是对象')
  })

  it('不写 bots 键等于空数组（serde default，不是错误）', function () {
    const parsed = parseChannels('{}')
    expect(parsed).toEqual({ ok: true, rows: [] })
  })

  it('bots 不是数组被拒', function () {
    const parsed = parseChannels('{"bots": {}}')
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.reason).toContain('必须是数组')
  })

  it('数组里混进非对象会被整体拒绝（不是跳过这一条）', function () {
    const parsed = parseChannels(JSON.stringify({ bots: [oneBot(), 7] }))
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.reason).toContain('bots[1] 不是对象')
  })
})

describe('平台：十个值，缺省是 onebot11', function () {
  it('十个允许值都在导出常量里', function () {
    expect([...BOT_PLATFORMS]).toEqual([
      'onebot11',
      'qq_official',
      'local',
      'wecom',
      'feishu',
      'dingtalk',
      'telegram',
      'discord',
      'webhook',
      'custom',
    ])
  })

  it('onebot11 + ws 地址是 ready，地址进入 url', function () {
    const row = rowOf(oneBot())
    expect(row.state).toBe('ready')
    expect(row.platform).toBe('onebot11')
    expect(row.url).toBe('ws://127.0.0.1:3001')
    expect(row.issue).toBe('')
  })

  it('不写 platform 等价于 onebot11，因此也要求 url', function () {
    const row = rowOf({ id: ID, url: 'ws://127.0.0.1:3001' })
    expect(row.platform).toBe('onebot11')
    expect(row.state).toBe('ready')
  })

  it('platform 写成对象是 -32002（旧测试用 {kind:"onebot11"} 断言能解析，是假绿）', function () {
    const row = rowOf({ id: ID, platform: { kind: 'onebot11' }, url: 'ws://127.0.0.1:3001' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('platform 类型不对')
  })

  it('不认识的平台名被拒并列出允许值', function () {
    // config/reader.rs：other => -32002 并列 platform_list()。
    const row = rowOf({ id: ID, platform: 'unknown_platform', url: 'ws://127.0.0.1:3001' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('unknown_platform')
    expect(row.suggestion).toContain('onebot11')
  })

  it('platform 空串被拒（核心不当它是"没写"）', function () {
    const row = rowOf({ id: ID, platform: '', url: 'ws://127.0.0.1:3001' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('空串')
  })
})

describe('onebot11 的 url：缺、空、协议错、写在 ws 上分别报', function () {
  it('缺 url 被判为起不来，并给出示例', function () {
    const row = rowOf({ id: ID })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('缺 url')
    expect(row.suggestion).toContain('ws://')
  })

  it('url 是空串与"没写"分开报（核心 require_onebot_url 也是这样分两支）', function () {
    const row = rowOf({ id: ID, url: '' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('空串')
  })

  it('url 不是字符串被拒', function () {
    const row = rowOf({ id: ID, url: 3001 })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('url 类型不对')
  })

  it('http:// 开头的地址被拒', function () {
    const row = rowOf({ id: ID, url: 'http://127.0.0.1:3001' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('ws://')
  })

  it('这次审计的核心错字段：地址写在 ws 上，核心读不到 -> 起不来', function () {
    const row = rowOf({ id: ID, ws: 'ws://127.0.0.1:3001' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('ws')
    expect(row.issue).toContain('url')
    expect(row.suggestion).toContain('改名为 url')
  })

  it('url 已经写对时，多余的 ws 只当备注（不误判成起不来）', function () {
    const row = rowOf(oneBot({ ws: 'ws://old:3001' }))
    expect(row.state).toBe('ready')
    expect(row.notes.join(' ')).toContain('ws 是未知字段')
  })

  it('地址值不会被 trim 掉首尾空白的检测：空白地址算空串', function () {
    expect(rowOf({ id: ID, url: '   ' }).state).toBe('problem')
  })
})

describe('qq_official 与 local', function () {
  it('qq_official 需要 appId 与 clientSecret，缺一个就起不来', function () {
    const missingBoth = rowOf({ id: ID, platform: 'qq_official' })
    expect(missingBoth.state).toBe('problem')
    expect(missingBoth.issue).toContain('appId')

    const missingSecret = rowOf({ id: ID, platform: 'qq_official', appId: 'app' })
    expect(missingSecret.state).toBe('problem')
    expect(missingSecret.issue).toContain('clientSecret')
  })

  it('凭据齐了是 ready，url 不显示（qq_official 不用它）', function () {
    const row = rowOf({
      id: ID,
      platform: 'qq_official',
      appId: 'app',
      clientSecret: 'secret',
      url: 'ws://ignored:1',
    })
    expect(row.state).toBe('ready')
    expect(row.url).toBe('')
    expect(row.notes.join(' ')).toContain('不使用')
  })

  it('local 是第三态：合法但不连真平台', function () {
    const row = rowOf({ id: ID, platform: 'local' })
    expect(row.state).toBe('local')
    expect(row.url).toBe('')
  })

  it('local 填了 url / token 只记备注，不判红', function () {
    const row = rowOf({ id: ID, platform: 'local', url: 'ws://x:1', token: 't' })
    expect(row.state).toBe('local')
    expect(row.notes.length).toBeGreaterThan(0)
  })
})

describe('新增平台：custom / telegram / 回调端口', function () {
  it('custom 需要合法的 customBot，合法后是 ready；url 不显示', function () {
    const row = rowOf({ id: ID, platform: 'custom', customBot: 'demo' })
    expect(row.state).toBe('ready')
    expect(row.url).toBe('')
    expect(row.detail).toContain('demo')

    const missing = rowOf({ id: ID, platform: 'custom' })
    expect(missing.state).toBe('problem')
    expect(missing.issue).toContain('customBot')

    const invalid = rowOf({ id: ID, platform: 'custom', customBot: '../demo' })
    expect(invalid.state).toBe('problem')
    expect(invalid.issue).toContain('customBot')
  })

  it('telegram 需要 token；填了 url 只记备注', function () {
    const ok = rowOf({ id: ID, platform: 'telegram', token: 't', url: 'https://api.telegram.org' })
    expect(ok.state).toBe('ready')
    expect(ok.notes.join(' ')).toContain('不使用')
    expect(rowOf({ id: ID, platform: 'telegram' }).state).toBe('problem')
  })

  it('webhook 需要 token 与 1..=65535 的 port', function () {
    const ok = rowOf({ id: ID, platform: 'webhook', token: 't', port: 18080 })
    expect(ok.state).toBe('ready')
    expect(ok.detail).toContain('18080')
    expect(rowOf({ id: ID, platform: 'webhook', token: 't' }).state).toBe('problem')
    expect(rowOf({ id: ID, platform: 'webhook', token: 't', port: 0 }).state).toBe('problem')
    expect(rowOf({ id: ID, platform: 'webhook', token: 't', port: '18080' }).state).toBe('problem')
  })
})


describe('id：核心按字符串比较，写法不一致就永远匹配不上', function () {
  it('规范小写带连字符的 UUID 通过', function () {
    expect(rowOf(oneBot()).state).toBe('ready')
  })

  it('大写会被拒并给出规范形式', function () {
    const upper = ID.toUpperCase()
    const row = rowOf(oneBot({ id: upper }))
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('字符串比较')
    expect(row.suggestion).toContain(ID)
  })

  it('32 位裸 hex 会被拒（能被 Uuid 解析，但匹配不上）', function () {
    const row = rowOf(oneBot({ id: ID.replace(/-/g, '') }))
    expect(row.state).toBe('problem')
    expect(row.suggestion).toContain(ID)
  })

  it('不是 UUID 的 id 被拒', function () {
    const row = rowOf(oneBot({ id: 'bot-1' }))
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('不是 UUID')
  })

  it('缺 id 时报的是"缺必填字段"', function () {
    const row = rowOf({ url: 'ws://127.0.0.1:3001' })
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('缺 id')
  })

  it('空串 id 被拒', function () {
    const row = rowOf(oneBot({ id: '' }))
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('空串')
  })
})

describe('未知字段与备注', function () {
  it('未知键只进 notes（核心 deserialize_with_warnings 只告警）', function () {
    const row = rowOf(oneBot({ nickname: '小助手' }))
    expect(row.state).toBe('ready')
    expect(row.notes.join(' ')).toContain('nickname')
    expect(row.notes.join(' ')).toContain('只告警')
  })

  it('_ 开头的备注键连告警都没有，也不进 notes', function () {
    const row = rowOf(oneBot({ _comment: '演示用' }))
    expect(row.state).toBe('ready')
    expect(row.notes).toEqual([])
  })

  it('重复 id 在第二条上记备注', function () {
    const rows = rowsOf([oneBot(), oneBot()])
    expect(rows[1]?.notes.join(' ')).toContain('重复')
  })
})

describe('limits 与其它类型错', function () {
  it('limits.memoryMb 写 0 会被夹到 1 MiB，记备注但不报错', function () {
    const row = rowOf(oneBot({ limits: { memoryMb: 0 } }))
    expect(row.state).toBe('ready')
    expect(row.notes.join(' ')).toContain('1 MiB')
  })

  it('limits 里的值类型错是 -32002', function () {
    const row = rowOf(oneBot({ limits: { memoryMb: '64' } }))
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('memoryMb')
  })

  it('limits 不是对象被拒', function () {
    expect(rowOf(oneBot({ limits: 64 })).state).toBe('problem')
  })

  it('selfId 不是整数被拒', function () {
    const row = rowOf(oneBot({ selfId: '123' }))
    expect(row.state).toBe('problem')
    expect(row.issue).toContain('selfId')
  })

  it('name 不是字符串被拒', function () {
    expect(rowOf(oneBot({ name: 1 })).state).toBe('problem')
  })

  it('name 缺失不判红：界面用 id 兜底', function () {
    expect(rowOf(oneBot()).name).toBe('')
  })
})

describe('安全：凭据值不进结构', function () {
  it('token / clientSecret 只判在不在，行里没有它们的值', function () {
    const row = rowOf(oneBot({ token: 'super-secret-token' }))
    expect(JSON.stringify(row)).not.toContain('super-secret-token')
    expect(Object.keys(row)).not.toContain('token')
  })

  it('qq_official 的 clientSecret 同样不出现在行里', function () {
    const row = rowOf({ id: ID, platform: 'qq_official', appId: 'app', clientSecret: 'shhh' })
    expect(JSON.stringify(row)).not.toContain('shhh')
  })
})

describe('channelCounts', function () {
  it('三档分别计数', function () {
    const rows = rowsOf([oneBot(), { id: ID, platform: 'local' }, { id: '', url: 'ws://x' }])
    const counts = channelCounts(rows)
    expect(counts.total).toBe(3)
    expect(counts.ready).toBe(1)
    expect(counts.local).toBe(1)
    expect(counts.problem).toBe(1)
    expect(channelCounts([])).toEqual({ ready: 0, local: 0, problem: 0, total: 0 })
  })
})
