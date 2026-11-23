import type {
  AdapterControlAction,
  AdapterEvent,
  AdapterInstance,
  AdapterState,
  AdapterStatusDetail,
  LandscapeData,
  Platform,
} from './types'

const runtimeBase = ((import.meta.env.VITE_RUNTIME_API as string | undefined) ?? 'http://127.0.0.1:8787').replace(/\/$/, '')
const BASE = runtimeBase.endsWith('/api') ? runtimeBase : `${runtimeBase}/api`
const REQUEST_TIMEOUT_MS = 6000

export type AdapterApiErrorKind = 'unreachable' | 'timeout' | 'http' | 'bad-data'

export class AdapterApiError extends Error {
  kind: AdapterApiErrorKind
  status?: number

  constructor(kind: AdapterApiErrorKind, message: string, status?: number) {
    super(message)
    this.name = 'AdapterApiError'
    this.kind = kind
    this.status = status
  }
}

async function request<T>(path: string, init?: RequestInit, timeoutMs = REQUEST_TIMEOUT_MS): Promise<T> {
  const controller = new AbortController()
  const timer = window.setTimeout(() => controller.abort(), timeoutMs)
  try {
    const res = await fetch(`${BASE}${path}`, {
      ...init,
      headers: { 'content-type': 'application/json', ...(init?.headers || {}) },
      signal: controller.signal,
    })
    const body = (await res.json().catch(() => null)) as { ok?: boolean; error?: string; reason?: string } | null
    if (!res.ok) {
      throw new AdapterApiError('http', body?.error || body?.reason || `${res.status} ${res.statusText}`, res.status)
    }
    return (body ?? {}) as T
  } catch (err) {
    if (err instanceof AdapterApiError) throw err
    if (err instanceof DOMException && err.name === 'AbortError') {
      throw new AdapterApiError('timeout', `请求超过 ${timeoutMs}ms 未返回`)
    }
    throw new AdapterApiError('unreachable', '运行层不可达，无法读取适配器状态')
  } finally {
    window.clearTimeout(timer)
  }
}

export interface AdapterListResponse {
  ok: boolean
  adapters: AdapterInstance[]
}

export async function fetchAdapters(): Promise<AdapterListResponse> {
  const data = await request<AdapterListResponse>('/adapters')
  return { ok: data.ok !== false, adapters: Array.isArray(data.adapters) ? data.adapters : [] }
}

export async function fetchAdapter(botId: string): Promise<AdapterStatusDetail> {
  return request<AdapterStatusDetail>(`/adapters/${encodeURIComponent(botId)}`)
}

export async function controlAdapter(
  botId: string,
  action: AdapterControlAction,
): Promise<{ ok: boolean; state?: AdapterState; reason?: string }> {
  return request<{ ok: boolean; state?: AdapterState; reason?: string }>(
    `/adapters/${encodeURIComponent(botId)}/${encodeURIComponent(action)}`,
    { method: 'POST', body: '{}' },
  )
}

export async function fetchAdapterEvents(botId: string, limit = 20): Promise<{ ok: boolean; events: AdapterEvent[] }> {
  const data = await request<{ ok: boolean; events?: AdapterEvent[]; recentEvents?: AdapterEvent[] }>(
    `/adapters/${encodeURIComponent(botId)}/events?limit=${limit}`,
  )
  return { ok: data.ok !== false, events: data.events || data.recentEvents || [] }
}

export interface LandscapeResponse {
  available: boolean
  reachable: boolean
  status?: number
  data: LandscapeData | null
  error?: string
}

/**
 * 读取平台版图（候选平台事实清单）。
 * 503 / 缺失时返回 available=false，由 UI 展示“版图数据缺失”，不渲染空表冒充。
 */
export async function fetchLandscape(): Promise<LandscapeResponse> {
  const controller = new AbortController()
  const timer = window.setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS)
  try {
    const res = await fetch(`${BASE}/platforms/landscape`, { signal: controller.signal })
    const body = (await res.json().catch(() => null)) as { ok?: boolean; error?: string; reason?: string } | null
    if (!res.ok) {
      return {
        available: false,
        reachable: true,
        status: res.status,
        data: null,
        error: body?.error || body?.reason || `HTTP ${res.status} ${res.statusText}`,
      }
    }
    return { available: true, reachable: true, status: res.status, data: (body ?? {}) as LandscapeData }
  } catch (err) {
    if (err instanceof AdapterApiError) return { available: false, reachable: false, data: null, error: err.message }
    return { available: false, reachable: false, data: null, error: '运行层不可达，无法读取平台版图' }
  } finally {
    window.clearTimeout(timer)
  }
}

/* ---------- 平台目录（创建弹窗优先读运行层，失败回退本地常量） ---------- */

export interface CatalogModeInfo {
  id: string
  label?: string
  summary?: string
  endpointHint?: string
  fields?: string[]
  defaultEvents?: string[]
  docsUrl?: string
}

export interface CatalogPlatformInfo {
  id: Platform
  label?: string
  modes?: CatalogModeInfo[]
}

export interface PlatformCatalog {
  platforms: CatalogPlatformInfo[]
}

/**
 * 拉取运行层平台目录；404 / 503 / 不可达时返回 null，由调用方回退本地常量。
 * 兼容 `/api/platforms`（{ catalog: { platforms } }）与未来的 `/api/platform-capabilities`（{ platforms }）。
 */
export async function fetchPlatformCatalog(): Promise<PlatformCatalog | null> {
  const controller = new AbortController()
  const timer = window.setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS)
  try {
    for (const path of ['/platforms', '/platform-capabilities']) {
      const res = await fetch(`${BASE}${path}`, { signal: controller.signal })
      if (!res.ok) continue
      const body = (await res.json().catch(() => null)) as Record<string, unknown> | null
      if (!body) continue
      const raw =
        ((body.catalog as { platforms?: unknown[] } | undefined)?.platforms as unknown[]) ||
        (body.platforms as unknown[]) ||
        []
      if (!Array.isArray(raw) || raw.length === 0) continue
      const platforms = raw
        .map((p) => p as Record<string, unknown>)
        .filter((p) => typeof p.id === 'string')
        .map((p) => ({
          id: p.id as Platform,
          label: typeof p.label === 'string' ? p.label : undefined,
          modes: Array.isArray(p.modes) ? (p.modes as CatalogModeInfo[]) : undefined,
        }))
      if (platforms.length) return { platforms }
    }
    return null
  } catch {
    return null
  } finally {
    window.clearTimeout(timer)
  }
}

export interface AdapterActionResult {
  ok: boolean
  status?: number
  result?: unknown
  latencyMs?: number | null
  error?: string
}

/** 下发适配器游戏/出站动作；501/400 原样返回错误，不在前端兜底成成功。 */
export async function runAdapterAction(
  botId: string,
  action: string,
  args: Record<string, unknown>,
): Promise<AdapterActionResult> {
  try {
    const data = await request<{
      ok?: boolean
      result?: unknown
      latencyMs?: number
      error?: string
      reason?: string
    }>(`/adapters/${encodeURIComponent(botId)}/action`, { method: 'POST', body: JSON.stringify({ action, args }) })
    return {
      ok: data.ok !== false,
      result: data.result,
      latencyMs: typeof data.latencyMs === 'number' ? data.latencyMs : null,
      error: data.ok === false ? data.error || data.reason : undefined,
    }
  } catch (err) {
    if (err instanceof AdapterApiError) return { ok: false, status: err.status, error: err.message }
    return { ok: false, error: '运行层不可达，动作未执行' }
  }
}
