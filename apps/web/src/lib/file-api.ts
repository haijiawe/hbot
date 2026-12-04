/**
 * Explorer 的文件写操作：只做参数归一与 wire 派发，不自己读写磁盘。
 *
 * `file_create` / `file_rename` / `file_delete` 早就存在于核心，但 Web 侧一直把它
 * 登记为“未使用”。这里补上动作层后，Explorer 的新建/重命名/删除才有唯一入口。
 *
 * 删除有两档：默认移入 `.hbot/trash`，也可显式永久删除；两条路都由核心的
 * workspace 路径守卫处理，UI 不直接碰磁盘。
 */

import type { ReadFileResult } from './ipc'
import { dispatch } from './ipc'

/** 项目内相对路径的 UI 预检；最终边界仍以核心的路径守卫为准。 */
export function projectPathError(raw: string): string | null {
  const path = raw.trim().replace(/\\/g, '/')
  if (path.length === 0) return '路径不能为空'
  if (path.startsWith('/') || /^[A-Za-z]:/.test(path)) return '请使用项目内相对路径，不要用绝对路径'
  const segments = path.split('/')
  if (segments.some((segment) => segment === '..')) return '路径不能包含 `..`'
  if (segments.some((segment) => segment.length === 0)) return '路径里不能有空目录名'
  if (segments[0] === '.hbot') return '`.hbot/` 是运行数据，不能当源码文件'
  if (path === 'hbot.d.ts') return '`hbot.d.ts` 由核心生成，不能手改'
  return null
}

/** 新建文件；目标已存在时核心报冲突，不覆盖。 */
export async function createFile(path: string, content = ''): Promise<ReadFileResult> {
  return dispatch({ type: 'file.create', path: normalizePath(path), content })
}

/** 重命名 / 移动文件。 */
export async function renameFile(from: string, to: string): Promise<void> {
  await dispatch({ type: 'file.rename', from: normalizePath(from), to: normalizePath(to) })
}

/** 删除文件；默认移入回收站，`permanent` 为真时永久删除。 */
export async function deleteFile(path: string, permanent = false): Promise<void> {
  await dispatch({ type: 'file.delete', path: normalizePath(path), toTrash: !permanent })
}

/** 新文件默认放在 `folder`（项目内目录，空串表示项目根）。 */
export function defaultCreatePath(folder: string, name = ''): string {
  const base = folder.trim().replace(/\\/g, '/').replace(/^\.\//, '').replace(/\/+$/, '')
  const leaf = name.trim().replace(/\\/g, '/')
  if (leaf.length === 0) return base.length === 0 ? '' : `${base}/`
  return base.length === 0 ? leaf : `${base}/${leaf}`
}

function normalizePath(raw: string): string {
  return raw.trim().replace(/\\/g, '/').replace(/^\.\//, '')
}
