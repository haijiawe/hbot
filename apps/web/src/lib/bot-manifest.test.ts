/**
 * hbot.json 校验与视图的回归测试。**判据来源是 Rust 核心，不是这里的期望值**：
 * 每条断言旁边都注明它对应 crates/ 里的哪一条规则，改判据必须先改核心。
 *
 * 三条曾经的假绿灯在这里被钉死：
 * 1. files 写成 bool 或 {} 也算"已声明" —— 核心是 FilesCapability { read, write }，
 *    类型错会整份清单加载失败；
 * 2. 设备能力写在 capabilities.device 并读它 —— 核心里没有这个字段（deny_unknown_fields），
 *    真正的授权层是 permissions.device.sub；
 * 3. 清单校验不过仍然给出 view —— 核心是一律拒载，界面就会显示"已声明"。
 */

import { describe, expect, it } from 'vitest'
import { limitsSummary, parseManifest, validateManifest, type CapabilityRow, type ManifestView } from './bot-manifest'

/** 最小可用清单：只有核心真正必填的两段（manifest.rs:453-470）。 */
function base(extra: Record<string, unknown> = {}): Record<string, unknown> {
  return { name: 'chat-bot', platform: { kind: 'local' }, ...extra }
}

function viewOf(raw: Record<string, unknown>): ManifestView {
  const parsed = parseManifest(JSON.stringify(raw))
  if (!parsed.ok) throw new Error('清单本该被接受：' + parsed.reason)
  return parsed.view
}

function issuesOf(raw: Record<string, unknown>): { path: string; message: string; suggestion: string }[] {
  return validateManifest(JSON.stringify(raw))
}

function paths(raw: Record<string, unknown>): string[] {
  return issuesOf(raw).map((issue) => issue.path)
}

function row(view: ManifestView, id: string): CapabilityRow {
  const found = view.capabilities.find((candidate) => candidate.id === id)
  if (found === undefined) throw new Error('没有这一行：' + id)
  return found
}

describe('parseManifest / 最小清单', function () {
  it('只有 name 与 platform 就能通过，entry 缺省为 src/main.ts', function () {
    const view = viewOf(base())
    expect(view.name).toBe('chat-bot')
    expect(view.entry).toBe('src/main.ts')
    expect(view.platform).toBe('local')
    expect(validateManifest(JSON.stringify(base()))).toEqual([])
  })

  it('能力行顺序固定为 12 行（面板靠它对齐）', function () {
    expect(viewOf(base()).capabilities.map((item) => item.id)).toEqual([
      'state.kv',
      'state.history',
      'state.sql',
      'state.files',
      'state.session',
      'ai',
      'timer',
      'jobs',
      'send',
      'notify',
      'webhook',
      'device',
    ])
  })

  it('没有可声明的字段时 declaredCount 是 0', function () {
    expect(viewOf(base()).declaredCount).toBe(0)
  })

  it('JSON 坏了给出人话而不是抛异常', function () {
    const parsed = parseManifest('{ oops')
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.reason).toContain('不是合法 JSON')
    expect(parsed.issues).toHaveLength(1)
  })

  it('顶层不是对象也拒绝（serde 的 Manifest 是结构体）', function () {
    const parsed = parseManifest('[]')
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.reason).toContain('顶层必须是对象')
  })
})

describe('未知字段：deny_unknown_fields 就是整份拒载', function () {
  it('capabilities.device 被拒，并被指到 permissions.device.sub', function () {
    // manifest.rs:113-156 的 Capabilities 里没有 device，且带 deny_unknown_fields。
    const issues = issuesOf(base({ capabilities: { device: { sub: ['screen'] } } }))
    expect(issues).toHaveLength(1)
    expect(issues[0]?.path).toBe('capabilities.device')
    expect(issues[0]?.message).toContain('HBOT_MANIFEST_INVALID')
    expect(issues[0]?.suggestion).toContain('permissions.device.sub')
  })

  it('顶层与 permissions 的未知键都被点名', function () {
    expect(paths(base({ device: {} }))).toEqual(['device'])
    expect(paths(base({ permissions: { hosts: ['a'] } }))).toEqual(['permissions.hosts'])
  })

  it('permissions.hosts 的建议是写 http 数组', function () {
    const issues = issuesOf(base({ permissions: { hosts: ['a'] } }))
    expect(issues[0]?.suggestion).toContain('permissions.http')
  })

  it('ScheduleSpec 与 JobSpec 的未知键不报（核心没有 deny_unknown_fields）', function () {
    // bot_timer.rs:161-181 与 bot_jobs.rs:184-195 都只有 rename_all，未知键被静默忽略。
    const view = viewOf(
      base({
        capabilities: {
          timer: [{ name: 'tick', when: { kind: 'every', everyMs: 60000 }, note: '备注' }],
          jobs: [{ name: 'sync', note: '备注' }],
        },
      }),
    )
    expect(row(view, 'timer').declared).toBe(true)
    expect(row(view, 'jobs').declared).toBe(true)
  })
})

describe('state.files：结构体不是布尔', function () {
  it('read 或 write 为真才算声明（bot_file.rs:67 的 is_declared）', function () {
    const readOnly = viewOf(base({ capabilities: { state: { files: { read: true, write: false } } } }))
    expect(row(readOnly, 'state.files').declared).toBe(true)
    expect(row(readOnly, 'state.files').detail).toBe('只读')

    const writeOnly = viewOf(base({ capabilities: { state: { files: { read: false, write: true } } } }))
    expect(row(writeOnly, 'state.files').detail).toBe('只写')

    const both = viewOf(base({ capabilities: { state: { files: { read: true, write: true } } } }))
    expect(row(both, 'state.files').detail).toBe('读 + 写')
  })

  it('空对象与两半都 false 都不算声明（旧实现把 {} 当已声明，是假绿）', function () {
    for (const files of [{}, { read: false, write: false }]) {
      const view = viewOf(base({ capabilities: { state: { files } } }))
      expect(row(view, 'state.files').declared).toBe(false)
      expect(row(view, 'state.files').detail).toBe('')
    }
  })

  it('files 写成 true 是类型错：核心会拒载，界面不能说已声明', function () {
    const parsed = parseManifest(JSON.stringify(base({ capabilities: { state: { files: true } } })))
    expect(parsed.ok).toBe(false)
    if (parsed.ok) throw new Error('不该通过')
    expect(parsed.issues[0]?.path).toBe('capabilities.state.files')
    expect(parsed.reason).toContain('files 是结构体')
  })

  it('files 里写 quotaMb 也是未知字段（配额在 limits 段）', function () {
    expect(paths(base({ capabilities: { state: { files: { quotaMb: 8 } } } }))).toEqual(['capabilities.state.files.quotaMb'])
  })
})

describe('设备能力：来自 permissions.device（授权层）', function () {
  it('sub 里的子能力进入视图与 detail', function () {
    const view = viewOf(base({ permissions: { device: { sub: ['screen', 'clipboard'] } } }))
    const device = row(view, 'device')
    expect(device.declared).toBe(true)
    expect(device.detail).toBe('screen / clipboard')
    // 行要说明自己读的是哪一段：面板照着 source 显示"授权"。
    expect(device.source).toBe('permissions.device')
    expect(view.device).toEqual({ sub: ['screen', 'clipboard'], apps: [] })
  })

  it('apps 只影响 detail，不单独构成声明', function () {
    const view = viewOf(base({ permissions: { device: { sub: ['window'], apps: ['notepad.exe'] } } }))
    expect(row(view, 'device').detail).toBe('window · 1 个应用')
    expect(row(viewOf(base({ permissions: { device: { apps: ['notepad.exe'] } } })), 'device').declared).toBe(false)
  })

  it('写 "screenshot" 这类不存在的子能力会被拒并列出合法值', function () {
    // crates/hbot-core/src/device.rs:35-48 的枚举只有 screen/ocr/input/window/clipboard。
    const issues = issuesOf(base({ permissions: { device: { sub: ['screenshot'] } } }))
    expect(issues[0]?.path).toBe('permissions.device.sub[0]')
    expect(issues[0]?.suggestion).toContain('screen')
    expect(issues[0]?.suggestion).toContain('clipboard')
  })

  it('permissions.device 不是对象时报类型错', function () {
    expect(paths(base({ permissions: { device: true } }))).toEqual(['permissions.device'])
  })
})

describe('定时器：when 是必填的形状（bot_timer.rs:73-92）', function () {
  it('every 与 daily 两种形状都能通过', function () {
    const view = viewOf(
      base({
        capabilities: {
          timer: [
            { name: 'tick', when: { kind: 'every', everyMs: 60000 } },
            { name: 'daily', when: { kind: 'daily', atMsOfDay: 32400000, utcOffsetMinutes: 480 }, conversation: 'g1' },
          ],
        },
      }),
    )
    expect(row(view, 'timer').declared).toBe(true)
    expect(row(view, 'timer').detail).toBe('2 条计划')
  })

  it('缺 when 是必填项缺失（旧测试里的 [{name:"a"}] 本身就不合法）', function () {
    const issues = issuesOf(base({ capabilities: { timer: [{ name: 'a' }] } }))
    expect(issues[0]?.path).toBe('capabilities.timer[0].when')
    expect(issues[0]?.message).toContain('缺少必填字段')
  })

  it('间隔越界被拒，路径点到 everyMs', function () {
    // MIN_INTERVAL_MS=1000 / MAX_INTERVAL_MS=86400000。
    expect(paths(base({ capabilities: { timer: [{ name: 'a', when: { kind: 'every', everyMs: 999 } }] } }))).toEqual([
      'capabilities.timer[0].when.everyMs',
    ])
    expect(paths(base({ capabilities: { timer: [{ name: 'a', when: { kind: 'every', everyMs: 86400001 } }] } }))).toEqual([
      'capabilities.timer[0].when.everyMs',
    ])
  })

  it('daily 的 atMsOfDay 必须小于一天、偏移在 -720..=840', function () {
    expect(
      paths(base({ capabilities: { timer: [{ name: 'a', when: { kind: 'daily', atMsOfDay: 86400000, utcOffsetMinutes: 0 } }] } })),
    ).toEqual(['capabilities.timer[0].when.atMsOfDay'])
    expect(
      paths(base({ capabilities: { timer: [{ name: 'a', when: { kind: 'daily', atMsOfDay: 0, utcOffsetMinutes: 841 } }] } })),
    ).toEqual(['capabilities.timer[0].when.utcOffsetMinutes'])
  })

  it('未知的触发类型被点名', function () {
    const issues = issuesOf(base({ capabilities: { timer: [{ name: 'a', when: { kind: 'cron' } }] } }))
    expect(issues[0]?.path).toBe('capabilities.timer[0].when.kind')
  })

  it('计划名重复与首尾空白都被拒', function () {
    const when = { kind: 'every', everyMs: 60000 }
    expect(paths(base({ capabilities: { timer: [{ name: 'a', when }, { name: 'a', when }] } }))).toEqual([
      'capabilities.timer[1].name',
    ])
    expect(paths(base({ capabilities: { timer: [{ name: ' a', when }] } }))).toEqual(['capabilities.timer[0].name'])
  })
})

describe('作业类型（bot_jobs.rs:184-195,462-498）', function () {
  it('只写 name 就够，缺省预算 60000 / 重试 0', function () {
    expect(issuesOf(base({ capabilities: { jobs: [{ name: 'sync' }] } }))).toEqual([])
  })

  it('预算与重试越界被拒', function () {
    expect(paths(base({ capabilities: { jobs: [{ name: 'sync', budgetMs: 999 }] } }))).toEqual(['capabilities.jobs[0].budgetMs'])
    expect(paths(base({ capabilities: { jobs: [{ name: 'sync', budgetMs: 600001 }] } }))).toEqual(['capabilities.jobs[0].budgetMs'])
    expect(paths(base({ capabilities: { jobs: [{ name: 'sync', retries: 6 }] } }))).toEqual(['capabilities.jobs[0].retries'])
  })

  it('名字重复被拒', function () {
    expect(paths(base({ capabilities: { jobs: [{ name: 'sync' }, { name: 'sync' }] } }))).toEqual(['capabilities.jobs[1].name'])
  })
})

describe('通知目标（bot_egress.rs:107-114,312-325）', function () {
  it('conversation + kind 齐全就通过', function () {
    const view = viewOf(base({ capabilities: { notify: { conversation: 'local:default', kind: 'private' } } }))
    expect(row(view, 'notify').declared).toBe(true)
    expect(row(view, 'notify').detail).toBe('local:default · private')
  })

  it('kind 写成 unknown 被拒：主动消息没有入站事件可继承类型', function () {
    const issues = issuesOf(base({ capabilities: { notify: { conversation: 'c1', kind: 'unknown' } } }))
    expect(issues[0]?.path).toBe('capabilities.notify.kind')
    expect(issues[0]?.message).toContain('unknown')
  })

  it('缺少必填字段被点名', function () {
    expect(paths(base({ capabilities: { notify: { kind: 'private' } } }))).toEqual(['capabilities.notify.conversation'])
    expect(paths(base({ capabilities: { notify: { conversation: 'c1' } } }))).toEqual(['capabilities.notify.kind'])
  })
})

describe('入站 Webhook（bot_webhook.rs:71-84,271-362）', function () {
  it('合法路由只写 path 与 secretEnv', function () {
    const view = viewOf(base({ capabilities: { webhook: [{ path: 'hooks/github', secretEnv: 'GH_SECRET' }] } }))
    expect(row(view, 'webhook').declared).toBe(true)
    expect(row(view, 'webhook').detail).toBe('1 条路由')
  })

  it('前导斜杠被拒（旧测试里的 "/x" 就是非法值）', function () {
    const issues = issuesOf(base({ capabilities: { webhook: [{ path: '/x', secretEnv: 'GH_SECRET' }] } }))
    expect(issues[0]?.path).toBe('capabilities.webhook[0].path')
    expect(issues[0]?.message).toContain('不能以')
  })

  it('缺 secretEnv 与非法环境变量名都被点名', function () {
    expect(paths(base({ capabilities: { webhook: [{ path: 'hook' }] } }))).toEqual(['capabilities.webhook[0].secretEnv'])
    expect(paths(base({ capabilities: { webhook: [{ path: 'hook', secretEnv: 'gh_secret' }] } }))).toEqual([
      'capabilities.webhook[0].secretEnv',
    ])
  })

  it('路由路径重复被拒', function () {
    const route = { path: 'hook', secretEnv: 'GH_SECRET' }
    expect(paths(base({ capabilities: { webhook: [route, route] } }))).toEqual(['capabilities.webhook[1].path'])
  })
})

describe('limits：上界是宿主硬上限，0 对配额是合法值（manifest.rs:570-614）', function () {
  it('四项都给上界会通过', function () {
    const view = viewOf(base({ limits: { handlerMs: 2000, heapMb: 32, maxPendingJobs: 8, quotaMb: 1024 } }))
    expect(view.limits).toEqual({ handlerMs: 2000, heapMb: 32, maxPendingJobs: 8, quotaMb: 1024 })
  })

  it('quotaMb 的 0 是"不限"，不是非法值（注释里专门警告过别抄成 == 0）', function () {
    expect(issuesOf(base({ limits: { quotaMb: 0 } }))).toEqual([])
    expect(viewOf(base({ limits: { quotaMb: 0 } })).limits.quotaMb).toBe(0)
  })

  it('逐项越界都会点名到字段', function () {
    expect(paths(base({ limits: { handlerMs: 0 } }))).toEqual(['limits.handlerMs'])
    expect(paths(base({ limits: { handlerMs: 2001 } }))).toEqual(['limits.handlerMs'])
    expect(paths(base({ limits: { heapMb: 0 } }))).toEqual(['limits.heapMb'])
    expect(paths(base({ limits: { heapMb: 65 } }))).toEqual(['limits.heapMb'])
    expect(paths(base({ limits: { maxPendingJobs: 0 } }))).toEqual(['limits.maxPendingJobs'])
    expect(paths(base({ limits: { maxPendingJobs: 1025 } }))).toEqual(['limits.maxPendingJobs'])
    expect(paths(base({ limits: { quotaMb: 1025 } }))).toEqual(['limits.quotaMb'])
  })

  it('负数报类型错（Rust 侧是无符号整数）', function () {
    expect(paths(base({ limits: { heapMb: -1 } }))).toEqual(['limits.heapMb'])
  })

  it('limits 里的未知键被拒', function () {
    expect(paths(base({ limits: { memoryMb: 64 } }))).toEqual(['limits.memoryMb'])
  })
})

describe('platform：kind 是开放字符串，只有 onebot11 校验 ws', function () {
  it('local 不需要 ws', function () {
    expect(issuesOf(base({ platform: { kind: 'local' } }))).toEqual([])
  })

  it('未知平台名是合法的元数据（核心不把它当枚举）', function () {
    // manifest.rs:1195-1247 的 unknown_platform_kinds_are_metadata_not_errors：
    // telegram 必须能解析；平台枚举的判据在 bots.json 一侧，不在清单里。
    expect(issuesOf(base({ platform: { kind: 'telegram' } }))).toEqual([])
    expect(viewOf(base({ platform: { kind: 'telegram' } })).platform).toBe('telegram')
  })

  it('onebot11 缺 ws 被拒并给出示例', function () {
    const issues = issuesOf(base({ platform: { kind: 'onebot11' } }))
    expect(issues[0]?.path).toBe('platform.ws')
    expect(issues[0]?.suggestion).toContain('ws://')
  })

  it('onebot11 的 ws 必须是 ws:// 或 wss:// 开头', function () {
    expect(paths(base({ platform: { kind: 'onebot11', ws: 'http://127.0.0.1:3001' } }))).toEqual(['platform.ws'])
    expect(issuesOf(base({ platform: { kind: 'onebot11', ws: 'ws://127.0.0.1:3001' } }))).toEqual([])
    expect(issuesOf(base({ platform: { kind: 'onebot11', ws: 'wss://bot.example.com/ws' } }))).toEqual([])
  })

  it('ws 进入视图（渠道面板要显示它）', function () {
    const view = viewOf(base({ platform: { kind: 'onebot11', ws: 'ws://127.0.0.1:3001' } }))
    expect(view.platformWs).toBe('ws://127.0.0.1:3001')
  })

  it('platform 缺 kind、kind 为空串、platform 不是对象都被拒', function () {
    expect(paths(base({ platform: {} }))).toEqual(['platform.kind'])
    expect(paths(base({ platform: { kind: '' } }))).toEqual(['platform.kind'])
    expect(paths(base({ platform: 'local' }))).toEqual(['platform'])
  })

  it('platform 里写 url 是未知字段（清单用 ws，bots.json 才用 url）', function () {
    expect(paths(base({ platform: { kind: 'local', url: 'ws://x' } }))).toEqual(['platform.url'])
  })
})

describe('entry：只拒逃逸与绝对路径（manifest.rs:529-548）', function () {
  it('相对路径与 ./ 前缀都合法', function () {
    expect(issuesOf(base({ entry: 'src/main.ts' }))).toEqual([])
    expect(issuesOf(base({ entry: './src/main.ts' }))).toEqual([])
    expect(issuesOf(base({ entry: 'src\\main.ts' }))).toEqual([])
  })

  it('.. 与盘符、前导分隔符被拒', function () {
    expect(paths(base({ entry: '../evil.ts' }))).toEqual(['entry'])
    expect(paths(base({ entry: 'src/../main.ts' }))).toEqual(['entry'])
    expect(paths(base({ entry: 'C:/bot/main.ts' }))).toEqual(['entry'])
    expect(paths(base({ entry: '/etc/passwd' }))).toEqual(['entry'])
  })

  it('entry 写成空串被拒', function () {
    expect(paths(base({ entry: '' }))).toEqual(['entry'])
  })

  it('entry 类型不是字符串被拒', function () {
    expect(paths(base({ entry: 1 }))).toEqual(['entry'])
  })
})

describe('name 与 httpHosts', function () {
  it('name 缺失、为空、只有空白都被拒', function () {
    expect(paths({ platform: { kind: 'local' } })).toEqual(['name'])
    expect(paths(base({ name: '' }))).toEqual(['name'])
    expect(paths(base({ name: '  ' }))).toEqual(['name'])
  })

  it('platform 缺失时给出可执行的建议', function () {
    const issues = issuesOf({ name: 'x' })
    expect(issues[0]?.path).toBe('platform')
    expect(issues[0]?.suggestion).toContain('local')
  })

  it('httpHosts 去重保序，空串被丢掉（Rust 侧是 Vec<String>，空串不算源）', function () {
    const view = viewOf(base({ permissions: { http: ['api.example.com', 'api.example.com', '', 'b.example.com'] } }))
    expect(view.httpHosts).toEqual(['api.example.com', 'b.example.com'])
  })

  it('http 里的非字符串条目是类型错（serde 会整份拒载）', function () {
    expect(paths(base({ permissions: { http: ['api.example.com', 7] } }))).toEqual(['permissions.http[1]'])
  })

  it('permissions.http 不是数组时报类型错', function () {
    expect(paths(base({ permissions: { http: 'api.example.com' } }))).toEqual(['permissions.http'])
  })
})

describe('limitsSummary（首页副标题）', function () {
  it('逐项拼起来，quotaMb 为 0 时说不限', function () {
    const view = viewOf(base({ limits: { handlerMs: 2000, heapMb: 32, quotaMb: 0 } }))
    expect(limitsSummary(view)).toBe('handler 2000 ms · 堆 32 MB · 文件配额不限')
  })

  it('没写 limits 时是空串（调用方显示"没有声明限额"）', function () {
    expect(limitsSummary(viewOf(base()))).toBe('')
  })

  it('非 0 配额与待处理上限都进入摘要', function () {
    const view = viewOf(base({ limits: { maxPendingJobs: 12, quotaMb: 5 } }))
    expect(limitsSummary(view)).toBe('待处理作业上限 12 · 文件配额 5 MB')
  })
})

describe('declaredCount', function () {
  it('数的是真声明：files 只在 read/write 为真时计入', function () {
    const view = viewOf(
      base({
        capabilities: { state: { kv: true, files: { read: false, write: false } }, ai: true },
        permissions: { device: { sub: ['screen'] } },
      }),
    )
    expect(view.declaredCount).toBe(3)
  })
})
