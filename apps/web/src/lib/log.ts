/**
 * 浏览器端的统一日志出口。
 *
 * 组件与 store 不直接碰 `console`：否则生产构建没有统一开关，也没法按级别过滤。
 * 级别约定：
 * - `debug` / `info` 只在开发与测试环境输出；
 * - `warn` / `error` 默认保留（用户现场排障需要），可用 `VITE_LOG_SILENT=1` 一键静音。
 *
 * 注意：这里只做“输出”，不负责把错误展示给用户——用户可见的错误仍必须进
 * `workspaceStore.error`（状态栏 `role="alert"`），不能只写日志。
 */

type LogLevel = 'debug' | 'info' | 'warn' | 'error'

const silent = import.meta.env.VITE_LOG_SILENT === '1'
const verbose = import.meta.env.DEV || import.meta.env.MODE === 'test'

function emit(level: LogLevel, args: unknown[]): void {
  if (silent) return
  if (!verbose && (level === 'debug' || level === 'info')) return
  console[level](...args)
}

export const log = {
  debug: (...args: unknown[]) => emit('debug', args),
  info: (...args: unknown[]) => emit('info', args),
  warn: (...args: unknown[]) => emit('warn', args),
  error: (...args: unknown[]) => emit('error', args),
}
