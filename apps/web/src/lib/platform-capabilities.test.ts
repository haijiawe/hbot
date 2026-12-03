import { describe, expect, it } from 'vitest'
import {
  capabilityLabel,
  groupActionLabel,
  sharedCapabilityLabels,
  splitPlatformCapabilities,
} from './platform-capabilities'

describe('platform-capabilities', () => {
  it('通用标签不进入平台专属，group: 标签单独归到群管', () => {
    expect(
      splitPlatformCapabilities({
        capabilities: [
          'receive',
          'send',
          'health',
          'ws-ping',
          'attachment',
          'group:mute',
          'group:kick',
        ],
      }),
    ).toEqual({
      exclusive: ['health', 'ws-ping', 'attachment'],
      groupActions: ['group:mute', 'group:kick'],
    })
  })

  it('没有 group: 标签就是没有群管能力，不按平台名猜', () => {
    expect(splitPlatformCapabilities({ capabilities: ['receive', 'send', 'health'] })).toEqual({
      exclusive: ['health'],
      groupActions: [],
    })
  })

  it('中文名只做展示映射，未知标签原样保留', () => {
    expect(capabilityLabel('attachment')).toBe('附件')
    expect(capabilityLabel('future-tag')).toBe('future-tag')
    expect(groupActionLabel('group:set_whole_ban')).toBe('全员禁言')
    expect(groupActionLabel('group:future')).toBe('future')
    expect(sharedCapabilityLabels()).toEqual(['接收消息', '发送消息'])
  })
})
