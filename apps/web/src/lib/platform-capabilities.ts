/**
 * 平台能力的展示口径：通用能力只出现一次，平台专属能力跟平台行放在一起。
 *
 * 后端 `platform_catalog` 的 `capabilities` 是一组稳定的能力标签：
 * - `receive` / `send` 是所有 native 平台共享的传输能力；
 * - `group:<action>` 是某个适配器额外实现的群管动作；
 * - 其余标签（health、attachment、ws-gateway、challenge 等）都是平台专属差异。
 *
 * 这里只做“分类 + 中文名”，不猜后端没返回的能力，也不把没有 group 标签的
 * 平台画成支持群管。
 */

import type { PlatformCatalogEntry } from './ipc'

export const SHARED_PLATFORM_CAPABILITY_IDS = ['receive', 'send'] as const

const SHARED = new Set<string>(SHARED_PLATFORM_CAPABILITY_IDS)

const CAPABILITY_LABELS: Record<string, string> = {
  receive: '接收消息',
  send: '发送消息',
  health: '健康探测',
  'ws-ping': 'WS 心跳',
  'op-ack': '事件 ACK',
  'callback-verify': '回调验签',
  challenge: '回调握手',
  attachment: '附件',
  hmac: 'HMAC 签名',
  'http-server': 'HTTP 服务',
  'ws-gateway': 'WS 网关',
  'long-poll': '长轮询',
  heartbeat: '心跳',
  'external-process': '外部进程',
  'stdio-jsonl': 'stdio JSONL',
  inject: '本地注入',
}

const GROUP_ACTION_LABELS: Record<string, string> = {
  mute: '禁言',
  unmute: '解禁',
  kick: '踢人',
  recall: '撤回',
  set_card: '改名片',
  set_admin: '设管理员',
  set_whole_ban: '全员禁言',
  set_title: '设头衔',
}

export function capabilityLabel(id: string): string {
  return CAPABILITY_LABELS[id] ?? id
}

export function groupActionLabel(id: string): string {
  const action = id.startsWith('group:') ? id.slice('group:'.length) : id
  return GROUP_ACTION_LABELS[action] ?? action
}

export interface PlatformCapabilityGroups {
  /** 平台额外实现、且不属于通用传输面的能力标签。 */
  exclusive: string[]
  /** `group:<action>` 标签；空数组表示该适配器没有实现群管。 */
  groupActions: string[]
}

export function splitPlatformCapabilities(
  entry: Pick<PlatformCatalogEntry, 'capabilities'>,
): PlatformCapabilityGroups {
  const exclusive: string[] = []
  const groupActions: string[] = []
  for (const id of entry.capabilities) {
    if (SHARED.has(id)) continue
    if (id.startsWith('group:')) {
      groupActions.push(id)
    } else {
      exclusive.push(id)
    }
  }
  return { exclusive, groupActions }
}

export function sharedCapabilityLabels(): string[] {
  return SHARED_PLATFORM_CAPABILITY_IDS.map(capabilityLabel)
}
