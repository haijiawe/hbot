//! 平台连接字段的展示元数据与回退表。
//!
//! 唯一事实来源是 `platform_catalog.connection_fields`（后端按适配器真实读取的键生成）。
//! 这里只补展示标签；目录读不到时用三个老平台的回退，**不把新平台硬编码**进 UI。

export interface ConnectionFieldMeta {
  label: string
  secret?: boolean
  placeholder?: string
  numeric?: boolean
}

/** 键就是 `platform_catalog.connectionFields` 里的 wire 键。 */
export const CONNECTION_FIELD_META: Readonly<Record<string, ConnectionFieldMeta>> = {
  url: { label: '回调地址 / WebSocket 地址', placeholder: 'ws://127.0.0.1:3001' },
  token: { label: 'Token（只写不读）', secret: true },
  appId: { label: 'AppID / ClientID' },
  clientSecret: { label: 'ClientSecret / Secret', secret: true },
  port: { label: '本机监听端口', numeric: true, placeholder: '18080' },
  agentId: { label: '企业微信 AgentID', placeholder: '1000002' },
  encryptKey: { label: '回调加密 Key', secret: true },
  apiBase: { label: 'API 根（可空）', placeholder: '留空用官方地址' },
  customBot: { label: '自定义 Bot 清单 id', placeholder: 'demo' },
  account: { label: '平台账号' },
  groups: { label: '分组 / 群号' },
}

/** 平台目录读不到时的保守回退（只覆盖三个老平台）。 */
export const FALLBACK_PLATFORM_FIELDS: Readonly<Record<string, readonly string[]>> = {
  local: [],
  onebot11: ['url', 'token'],
  qq_official: ['appId', 'clientSecret'],
}
