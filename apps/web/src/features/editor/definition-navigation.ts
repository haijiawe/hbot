/**
 * “转到定义”的本地实现。
 *
 * Monaco 0.57 的 `index.js` 在当前 Vite 预打包里没有把 goToCommands 的动作挂到
 * 编辑器实例（`editor.action.revealDefinition` 取不到），但 TS worker 本身可用。
 * 这里直接走 `typescript.getTypeScriptWorker()`，把相对依赖读成 extra lib，
 * 再按 definition 的 textSpan 打开目标文件；F12 与右键菜单共用同一个动作。
 */

import * as monaco from 'monaco-editor'
import { dispatch } from '../../lib/ipc'
import { log } from '../../lib/log'
import { modelUri, pathFromUri } from '../../lib/monaco/model-uri'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { loadTypeScriptImports, offsetToLineColumn, projectPathFromUri } from './ts-project'

const extraLibs = new Map<string, monaco.IDisposable>()

/** 当前打开的文件成为 model 后，extra lib 让位给真 model，避免两份内容不一致。 */
export function releaseTypeScriptLib(path: string): void {
  const lib = extraLibs.get(path)
  if (lib === undefined) return
  lib.dispose()
  extraLibs.delete(path)
}

export function disposeTypeScriptLibs(): void {
  for (const lib of extraLibs.values()) lib.dispose()
  extraLibs.clear()
}

function registerTypeScriptLib(path: string, content: string): void {
  // 已经打开的 model 是 worker 的权威来源；不要再塞一份可能过期的 extra lib。
  if (monaco.editor.getModel(modelUri(path)) !== null) return
  extraLibs.get(path)?.dispose()
  extraLibs.set(
    path,
    monaco.typescript.typescriptDefaults.addExtraLib(content, modelUri(path).toString()),
  )
}

async function readProjectFile(path: string): Promise<string> {
  const result = await dispatch({ type: 'fs.read', path })
  return result.content
}

async function ensureImports(model: monaco.editor.ITextModel): Promise<void> {
  const path = pathFromUri(model.uri)
  if (path.length === 0) return
  await loadTypeScriptImports({
    startPath: path,
    source: model.getValue(),
    readFile: readProjectFile,
    register: registerTypeScriptLib,
  })
}

/** 打开文件后预热它的相对依赖；失败只记日志，不影响打开本身。 */
export function warmTypeScriptProject(path: string, source: string): void {
  void loadTypeScriptImports({
    startPath: path,
    source,
    readFile: readProjectFile,
    register: registerTypeScriptLib,
  }).catch((error: unknown) => log.warn('预热 TS 依赖失败', error))
}

async function revealDefinition(editor: monaco.editor.ICodeEditor): Promise<void> {
  const model = editor.getModel()
  const position = editor.getPosition()
  if (model === null || position === null) return
  const currentPath = pathFromUri(model.uri)
  if (currentPath.length === 0) return

  try {
    await ensureImports(model)
    const worker = await monaco.typescript.getTypeScriptWorker()
    const client = await worker(model.uri)
    const definitions = await client.getDefinitionAtPosition(model.uri.toString(), model.getOffsetAt(position))
    const definition = definitions?.find((item) => item.textSpan !== undefined)
    if (definition === undefined) return

    const targetPath = projectPathFromUri(definition.fileName)
    if (targetPath === null) return
    const targetModel = monaco.editor.getModel(modelUri(targetPath))
    const targetText = targetModel?.getValue() ?? await readProjectFile(targetPath)
    const target = offsetToLineColumn(targetText, definition.textSpan.start)

    // 同文件定义直接移动光标；跨文件交给 store 开标签并按行/列消费 reveal。
    if (targetPath === currentPath) {
      editor.setPosition({ lineNumber: target.line, column: target.column })
      editor.revealLineInCenter(target.line)
      editor.focus()
      return
    }
    await useWorkspaceStore.getState().openAt(targetPath, target.line, target.column)
  } catch (error) {
    log.error('转到定义失败', error)
    useWorkspaceStore.getState().reportError(`转到定义失败：${error instanceof Error ? error.message : String(error)}`)
  }
}

/** F12 + 右键导航菜单。返回的 disposable 随编辑器一起释放。 */
export function installDefinitionNavigation(
  editor: monaco.editor.IStandaloneCodeEditor,
): monaco.IDisposable {
  return editor.addAction({
    id: 'hbot.revealDefinition',
    label: '转到定义',
    keybindings: [monaco.KeyCode.F12],
    contextMenuGroupId: 'navigation',
    contextMenuOrder: 1.5,
    run: (instance) => {
      void revealDefinition(instance)
    },
  })
}
