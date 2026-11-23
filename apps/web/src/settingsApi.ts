/**
 * 宿主设置的 Rust IPC 传输层。
 *
 * `settings_get` 是只读快照：不返回密钥明文，也不写 `agent.json`。配置不完整时
 * 命令仍然成功，诊断在 `modelError` / `sandboxError` 里；页面负责展示，不把
 * “未配置”误报成 IPC 失败。
 */

import type { SandboxMode, SettingsStatus } from './generated'
import { dispatchRustData } from './rustRpc'

const SANDBOX_MODES: SandboxMode[] = ['read_only', 'workspace_write', 'danger']

function isNullableString(value: unknown): value is string | null {
  return value === null || typeof value === 'string'
}

function isStringArray(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((item) => typeof item === 'string')
}

function isSandboxMode(value: unknown): value is SandboxMode | null {
  return value === null || (typeof value === 'string' && SANDBOX_MODES.includes(value as SandboxMode))
}

function isSettingsStatus(value: unknown): value is SettingsStatus {
  if (typeof value !== 'object' || value === null) return false
  const record = value as Record<string, unknown>
  return (
    typeof record.dataDir === 'string' &&
    typeof record.configPath === 'string' &&
    typeof record.configFileExists === 'boolean' &&
    typeof record.modelConfigured === 'boolean' &&
    typeof record.provider === 'string' &&
    isNullableString(record.baseUrl) &&
    isNullableString(record.model) &&
    (record.maxSteps === null || typeof record.maxSteps === 'number') &&
    typeof record.apiKeySet === 'boolean' &&
    isStringArray(record.envOverrides) &&
    isNullableString(record.modelError) &&
    isSandboxMode(record.sandboxMode) &&
    isStringArray(record.allowedPrograms) &&
    isNullableString(record.sandboxError)
  )
}

/** 读取宿主设置快照；形状不符按协议错误处理，不在页面里猜字段。 */
export async function fetchSettingsStatus(): Promise<SettingsStatus> {
  const data = await dispatchRustData<unknown>({ type: 'settings_get' })
  if (!isSettingsStatus(data)) throw new Error('settings_get 返回的形状不符合 SettingsStatus')
  return data
}
