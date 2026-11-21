/**
 * 目录选择器：「打开项目 / 新建项目」里点「浏览…」展开的一层目录浏览。
 *
 * 为什么不是原生选择器：桌面壳没有 `tauri-plugin-dialog`（为一条失败路径多背一个
 * 插件依赖不划算，见 `crates/hbot-desktop/src/lib.rs` 的说明），而 Web 侧自己写
 * `IFileOpenDialog` 要 unsafe。所以走新契约命令 `dir_list`：宿主级、只读一层、
 * 只认绝对路径 —— 选项目的时候**还没有项目**，用不了 `workspace.tree` 那套路径守卫。
 *
 * 刻意不枚举盘符：逐个 `is_dir()` 在断连的网络盘上会把界面卡住；往上走靠
 * `listing.parent`，Windows 用户要从盘根开始就先在输入框里打 `C:\`。
 *
 * 并发：用户连着点两下时，先发的请求可能后回。用 `requestSeq` 只认最后一次，
 * 否则会出现「点进 src，界面却停在上一个目录」这种无法复现的错位。
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import type { DirListing } from '../../generated'
import { errorMessage } from '../../lib/format'
import { dispatch } from '../../lib/ipc'

interface DirectoryBrowserProps {
  /** 选定一个目录（绝对路径）。
   */
  onPick: (dir: string) => void
  /** 收起浏览器，不改变已填的路径。 */
  onCancel: () => void
}

export function DirectoryBrowser({ onPick, onCancel }: DirectoryBrowserProps) {
  const [listing, setListing] = useState<DirListing | null>(null)
  const [busy, setBusy] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const requestSeq = useRef(0)

  const load = useCallback(async (path: string | null) => {
    const seq = requestSeq.current + 1
    requestSeq.current = seq
    setBusy(true)
    setError(null)
    try {
      const next = await dispatch({ type: 'dir.list', path })
      if (requestSeq.current !== seq) return
      setListing(next)
      setBusy(false)
    } catch (failure) {
      if (requestSeq.current !== seq) return
      // 读不出的目录（权限、盘符不存在）只影响这一次浏览：把原因就地显示，
      // 已填的路径保持不动，用户可以往上退一层重试。
      setError(errorMessage(failure))
      setBusy(false)
    }
  }, [])

  useEffect(() => {
    void load(null)
  }, [load])

  const current = listing?.path ?? ''
  const parent = listing?.parent ?? null
  const atStart = current.length === 0

  return (
    <div className="directory-browser" role="group" aria-label="选择目录">
      <div className="directory-browser__head">
        <span className="directory-browser__path" title={atStart ? '起点' : current}>
          {busy ? '正在读取…' : atStart ? '从这里开始选' : current}
        </span>
        <div className="directory-browser__nav">
          <button
            type="button"
            className="button"
            disabled={busy || parent === null}
            onClick={() => void load(parent)}
          >
            上一级
          </button>
          <button type="button" className="button" onClick={onCancel}>
            收起
          </button>
        </div>
      </div>

      {error === null ? null : (
        <p className="inline-error" role="alert">
          {error}
        </p>
      )}

      <ul className="directory-browser__list">
        {(listing?.entries ?? []).map((entry) =>
          entry.isDir ? (
            <li key={entry.path}>
              <button
                type="button"
                className="directory-browser__entry"
                onClick={() => void load(entry.path)}
              >
                {entry.name}
              </button>
            </li>
          ) : (
            // 文件不可选：项目根必须是目录。灰着显示是为了让用户确认「东西在这儿」，
            // 而不是让他在空列表里怀疑路径打错了。
            <li key={entry.path}>
              <span className="directory-browser__entry directory-browser__entry--file">{entry.name}</span>
            </li>
          ),
        )}
      </ul>

      <div className="directory-browser__actions">
        <button
          type="button"
          className="button button--primary"
          disabled={busy || atStart}
          onClick={() => onPick(current)}
        >
          选择此目录
        </button>
      </div>
    </div>
  )
}