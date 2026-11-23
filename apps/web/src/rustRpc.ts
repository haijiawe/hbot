/**
 * Tauri IPC 的唯一传输底座。
 *
 * 所有 Rust 命令都从 `__TAURI_INTERNALS__.invoke` 进来；`dispatch` 只负责把
 * `Command` DTO 送进 Rust。浏览器预览没有 IPC 时明确报错，不退回 mock。
 */

interface TauriInternals {
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>
}

export type RpcResponse =
  | { type: 'ok'; data?: unknown }
  | { type: 'error'; error: { code: number; message: string; data?: unknown } }

function internals(): TauriInternals | null {
  if (typeof window === 'undefined') return null
  return (window as Window & { __TAURI_INTERNALS__?: TauriInternals }).__TAURI_INTERNALS__ ?? null
}

export function rustRpcAvailable(): boolean {
  return internals() !== null
}

export async function invokeRust<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const bridge = internals()
  if (!bridge) throw new Error('需要 Rust 桌面端：浏览器开发页没有 Tauri IPC')
  return bridge.invoke<T>(cmd, args)
}

/** 发一条 Rust `Command`；返回原始 `data`，由调用方按 DTO 收窄。 */
export async function dispatchRust(command: Record<string, unknown>): Promise<unknown> {
  const response = await invokeRust<RpcResponse>('dispatch', { command })
  if (response.type === 'error') {
    throw new Error(response.error.message || `Rust 命令失败（${response.error.code}）`)
  }
  return response.data
}

/** 发一条必须有返回数据的命令；`data` 缺失按协议错误处理，不静默当空值。 */
export async function dispatchRustData<T>(command: Record<string, unknown>): Promise<T> {
  const data = await dispatchRust(command)
  if (data === undefined || data === null) throw new Error('Rust 命令成功但没有返回 data')
  return data as T
}
