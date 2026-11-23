/**
 * 能力卡 readiness：把“目录里有没有、凭据够不够、模式对不对、适配器跑没跑”合成一个四态判断。
 *
 * 四态（验收口径）：
 *   adapter_not_implemented  适配器未实现
 *   mode_mismatch            接入模式与实例不匹配
 *   not_configured           缺凭据 / 尚未连接
 *   configured               配置就绪、适配器未连（可干跑）
 *   connected                已连接（可收发）
 *   error / stopped          异常或已停止
 */
import { capabilityReadiness } from '../platform-capabilities.mjs'

export const ADAPTER_READINESS_LABEL = {
  adapter_not_implemented: '适配器未实现',
  mode_mismatch: '模式不匹配',
  not_configured: '未配置凭据',
  configured: '已配置未连接',
  connected: '已连接',
  error: '异常',
  stopped: '已停止',
  missing: '能力不存在',
}

const DISCONNECTED = new Set(['not_configured', 'credentials_missing', 'error', 'stopped', 'not_implemented'])

export function adapterReadinessStatus(adapter) {
  if (!adapter || adapter.implemented === false || adapter.state === 'not_implemented') return 'adapter_not_implemented'
  if (adapter.state === 'connected') return 'connected'
  if (adapter.state === 'error') return 'error'
  if (adapter.state === 'stopped') return 'stopped'
  if (DISCONNECTED.has(adapter.state)) return 'not_configured'
  return 'configured'
}

/**
 * @param {{ capability: object|string, profile?: object, adapter?: object }} input
 */
export function capabilityReadinessWithAdapter({ capability, profile, adapter } = {}) {
  const base = capabilityReadiness(capability, profile)
  if (base.status === 'missing') return { ...base, adapter: adapter || null, label: ADAPTER_READINESS_LABEL.missing }

  if (!adapter || adapter.implemented === false) {
    return {
      ...base,
      ready: false,
      status: 'adapter_not_implemented',
      adapter: adapter || null,
      label: ADAPTER_READINESS_LABEL.adapter_not_implemented,
      missing: [...base.missing, `适配器 ${adapter?.id || ''} 未实现`].filter(Boolean),
    }
  }

  if (base.modeOk === false) {
    return {
      ...base,
      ready: false,
      status: 'mode_mismatch',
      adapter,
      label: ADAPTER_READINESS_LABEL.mode_mismatch,
    }
  }

  if (!base.ready || adapter.state === 'not_configured' || adapter.state === 'credentials_missing') {
    return {
      ...base,
      ready: false,
      status: 'not_configured',
      adapter,
      label: ADAPTER_READINESS_LABEL.not_configured,
    }
  }

  const status = adapterReadinessStatus(adapter)
  const ready = status === 'connected' || status === 'configured'
  return {
    ...base,
    ready,
    status,
    adapter,
    label: ADAPTER_READINESS_LABEL[status] || status,
  }
}

/** 给实例级汇总用：一个 bot 的适配器状态短句 */
export function adapterStateLabel(adapter) {
  if (!adapter) return '未登记'
  if (adapter.implemented === false || adapter.state === 'not_implemented') return '适配器未实现'
  const map = {
    not_configured: '未配置',
    credentials_missing: '缺凭据',
    ready: '已就绪',
    connecting: '连接中',
    connected: '已连接',
    reconnecting: '重连中',
    error: '异常',
    stopped: '已停止',
  }
  return map[adapter.state] || adapter.state
}
