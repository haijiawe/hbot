/**
 * 「打开项目…」/「新建项目…」的对话框（命令面板的两条命令弹它）。
 *
 * 路径可以**粘贴**，也可以点「浏览…」用 `directory-browser.tsx` 选 —— 后者走宿主级
 * 只读命令 `dir_list`（不挂在项目上，因为选项目的时候还没有项目）。不接原生文件
 * 选择器的理由见那个文件头：桌面壳没有 dialog 插件，自己写 COM 要 unsafe。
 *
 * 状态在 `stores/workspace-store.ts` 的 `projectDialog`（命令面板只负责"发起"，
 * 面板执行完命令就卸载了，真正的渲染在 `app/botdeck-shell.tsx`）。
 *
 * 焦点（批次 8 ④）：交给 `lib/focus-trap.ts` 的 `useFocusTrap` —— 打开时焦点进第一个
 * 可聚焦元素（项目路径输入框）、Tab/Shift+Tab 在对话框内循环、Esc 关闭、关闭后把焦点
 * 还给打开它的元素。Esc 在目录浏览器展开时**先收起浏览器**、再按一次才关对话框：
 * 否则用户按 Esc 想退出浏览，结果整个对话框连同已填路径一起没了。
 */

import { useEffect, useRef, useState } from 'react'
import '../../styles/command-palette.css'
import { useFocusTrap } from '../../lib/focus-trap'
import { errorMessage } from '../../lib/format'
import { createProject, connectRemoteRuntime, openProject } from '../../lib/project-actions'
import { PROJECT_TEMPLATES } from '../../lib/project-templates'
import { PROJECT_PRESETS } from '../../lib/project-presets'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { DirectoryBrowser } from './directory-browser'

interface ProjectDialogProps {
  /** 成功后的提示（状态栏的 `notice` 行）；不传就只在状态栏留错误。 */
  onNotice?: (message: string) => void
}

export function ProjectDialog({ onNotice }: ProjectDialogProps) {
  const mode = useWorkspaceStore((state) => state.projectDialog)
  const initialTemplate = useWorkspaceStore((state) => state.projectTemplate)
  const close = useWorkspaceStore((state) => state.closeProjectDialog)
  const [path, setPath] = useState('')
  const [remoteUrl, setRemoteUrl] = useState('')
  const [remoteToken, setRemoteToken] = useState('')
  const [name, setName] = useState('')
  const [template, setTemplate] = useState('')
  const [preset, setPreset] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [browsing, setBrowsing] = useState(false)
  const formRef = useRef<HTMLFormElement | null>(null)

  // 每次换模式重新开始（对话框也可能在打开状态下被另一条命令改成另一种模式）。
  useEffect(() => {
    setPath('')
    setRemoteUrl('')
    setRemoteToken('')
    setName('')
    setTemplate(initialTemplate ?? '')
    setPreset('')
    setError(null)
    setBusy(false)
    setBrowsing(false)
  }, [mode, initialTemplate])

  // 打开/关闭由 `mode` 驱动：关闭时 active=false，陷阱只做清理（把焦点还回去）。
  // Esc 两级：浏览器展开时先收起（对话框与已填路径都留着）。
  useFocusTrap(formRef, {
    active: mode !== null,
    onClose: () => {
      if (browsing) setBrowsing(false)
      else close()
    },
  })

  if (mode === null) return null

  const creating = mode === 'create'
  const remote = mode === 'remote'
  const title = creating ? '新建项目' : remote ? '连接远程 runtime' : '打开项目'
  const submitLabel = creating ? '创建' : remote ? '连接' : '打开'

  async function submit(): Promise<void> {
    if (busy) return
    if (remote) {
      if (remoteUrl.trim().length === 0) {
        setError('请填写远程 runtime 地址，例如 wss://bot.example.com/ws。')
        return
      }
      if (remoteToken.trim().length === 0) {
        setError('请填写远程 runtime 的 token（与服务器 --token / HBOT_TOKEN 一致）。')
        return
      }
      setBusy(true)
      setError(null)
      try {
        const root = await connectRemoteRuntime(remoteUrl, remoteToken)
        close()
        onNotice?.(`已连接远程 runtime：${remoteUrl.trim()}`)
        // `root` 是 `remote://…` 连接键，状态栏显示的地址已经足够，不重复展示内部键。
        void root
      } catch (failure) {
        setError(errorMessage(failure))
        setBusy(false)
      }
      return
    }
    if (path.trim().length === 0) {
      setError('请粘贴项目绝对路径，或点「浏览…」选一个目录。')
      return
    }
    if (creating && name.trim().length === 0) {
      setError('请填写项目名称。')
      return
    }
    setBusy(true)
    setError(null)
    try {
      const root = creating
        ? await createProject(
            path,
            name,
            template.length > 0 ? template : null,
            preset.length > 0 ? preset : null,
          )
        : await openProject(path)
      close()
      onNotice?.(creating ? `已新建项目：${root}` : `已打开项目：${root}`)
    } catch (failure) {
      // 动作层已经把原因写进状态栏（`reportError`），这里同步显示在对话框里，
      // 用户可以就地改路径重试，不用去状态栏找原因。
      setError(errorMessage(failure))
      setBusy(false)
    }
  }

  return (
    <div className="palette-backdrop">
      <form
        ref={formRef}
        className="palette project-dialog"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onSubmit={(event) => {
          event.preventDefault()
          void submit()
        }}
      >
        <h2 className="project-dialog__title">{title}</h2>

        {remote ? (
          <>
            <label className="project-dialog__field">
              <span className="project-dialog__label">Runtime 地址</span>
              <input
                className="project-dialog__input"
                value={remoteUrl}
                spellCheck={false}
                autoComplete="off"
                placeholder="wss://bot.example.com/ws"
                aria-label="Runtime 地址"
                onChange={(event) => setRemoteUrl(event.target.value)}
              />
              <span className="project-dialog__hint">
                支持 ws:// / wss://，也可以填 http(s):// 自动换协议。生产环境请用 wss（前置反向代理终止
                TLS）。
              </span>
            </label>
            <label className="project-dialog__field">
              <span className="project-dialog__label">Token</span>
              <input
                className="project-dialog__input"
                value={remoteToken}
                type="password"
                spellCheck={false}
                autoComplete="off"
                placeholder="与服务器 --token / HBOT_TOKEN 一致"
                aria-label="Runtime Token"
                onChange={(event) => setRemoteToken(event.target.value)}
              />
              <span className="project-dialog__hint">
                只用于本次连接的 auth 首帧；不会写进当前项目的 hbot.json。服务器用 `hbot serve
                --project &lt;目录&gt; --bind 0.0.0.0:8787 --allow-remote` 启动。
              </span>
            </label>
          </>
        ) : (
          <>
        <label className="project-dialog__field">
          <span className="project-dialog__label">项目路径</span>
          <div className="project-dialog__path-row">
            <input
              className="project-dialog__input"
              value={path}
              spellCheck={false}
              autoComplete="off"
              placeholder="C:\\work\\my-bot"
              aria-label="项目路径"
              onChange={(event) => setPath(event.target.value)}
            />
            <button
              type="button"
              className="button"
              aria-expanded={browsing}
              onClick={() => setBrowsing((open) => !open)}
            >
              浏览…
            </button>
          </div>
          <span className="project-dialog__hint">
            可以点「浏览…」选目录，也可以直接粘贴项目根的绝对路径（例如 C:\work\my-bot）。
          </span>
        </label>

        {browsing ? (
          <DirectoryBrowser
            onPick={(dir) => {
              setPath(dir)
              setBrowsing(false)
            }}
            onCancel={() => setBrowsing(false)}
          />
        ) : null}
          </>
        )}

        {creating ? (
          <label className="project-dialog__field">
            <span className="project-dialog__label">项目名称</span>
            <input
              className="project-dialog__input"
              value={name}
              spellCheck={false}
              autoComplete="off"
              placeholder="my-bot"
              aria-label="项目名称"
              onChange={(event) => setName(event.target.value)}
            />
            <span className="project-dialog__hint">名称写进 hbot.json，目录为空或不存在时由核心创建。</span>
          </label>
        ) : null}

        {creating ? (
          <label className="project-dialog__field">
            <span className="project-dialog__label">起始模板</span>
            <select
              className="project-dialog__input"
              value={template}
              aria-label="起始模板"
              onChange={(event) => {
                setTemplate(event.target.value)
                if (event.target.value.length > 0) setPreset('')
              }}
            >
              <option value="">标准脚手架（空白对话 Bot）</option>
              {PROJECT_TEMPLATES.map((option) => (
                <option key={option.id} value={option.id}>
                  {option.name}
                </option>
              ))}
            </select>
            <span className="project-dialog__hint">
              模板决定 src/main.ts 的起始代码与 hbot.json 的能力声明；创建后仍可编辑。
            </span>
          </label>
        ) : null}

        {creating ? (
          <label className="project-dialog__field">
            <span className="project-dialog__label">Bot 类型 preset（可选）</span>
            <select
              className="project-dialog__input"
              value={preset}
              aria-label="Bot 类型 preset"
              onChange={(event) => {
                setPreset(event.target.value)
                if (event.target.value.length > 0) setTemplate('')
              }}
            >
              <option value="">不用 preset（按上面的模板创建）</option>
              {PROJECT_PRESETS.map((option) => (
                <option key={option.id} value={option.id}>
                  {option.name} — {option.summary}
                </option>
              ))}
            </select>
            <span className="project-dialog__hint">
              preset 会带上起步功能包、能力声明、人设和 preset.json；与起始模板互斥。
            </span>
          </label>
        ) : null}

        {error === null ? null : (
          <p className="inline-error" role="alert">
            {error}
          </p>
        )}

        <div className="project-dialog__actions">
          <button type="button" className="button" onClick={close} disabled={busy}>
            取消
          </button>
          <button type="submit" className="button button--primary" disabled={busy}>
            {busy ? '正在处理…' : submitLabel}
          </button>
        </div>
      </form>
    </div>
  )
}