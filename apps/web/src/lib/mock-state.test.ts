import { describe, expect, it } from 'vitest'
import { parseManifest } from './bot-manifest'
import { HBOT_JSON } from './mock-state'

describe('mock 项目的 hbot.json', () => {
  it('能通过当前清单校验，不会把演示项目展示成坏清单', () => {
    const parsed = parseManifest(HBOT_JSON)
    if (!parsed.ok) throw new Error(parsed.reason)

    expect(parsed.view.platform).toBe('onebot11')
    expect(parsed.view.platformWs).toBe('ws://127.0.0.1:3001')
    expect(parsed.view.declaredCount).toBe(2)
  })
})
