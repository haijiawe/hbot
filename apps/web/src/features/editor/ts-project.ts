/**
 * TS 项目的相对 import 发现与预读。
 *
 * Monaco 的 TS worker 只认识“已创建 model”的文件；打开 `src/main.ts` 时，
 * `./lib/reply` 还没 model，`getDefinitionAtPosition` 只能退回同文件的 import alias。
 * 这里把相对依赖按需读成 extra lib，给 F12/转到定义一条可解析的跨文件路径。
 */

/** 从源码里找相对 import/export-from（只接受 `./`、`../`）。 */
export function extractRelativeImports(source: string): string[] {
  const pattern = /(?:from\s+|import\s*\(\s*|import\s+)['"]((?:\.\.?\/)[^'"]+)['"]/g
  const specifiers = new Set<string>()
  for (const match of source.matchAll(pattern)) {
    const specifier = match[1]
    if (specifier !== undefined) specifiers.add(specifier)
  }
  return [...specifiers]
}

/** 把 `src/main.ts` + `./lib/reply` 解析成项目内候选路径。越出项目根返回空。 */
export function resolveImportCandidates(fromPath: string, specifier: string): string[] {
  const clean = specifier.replace(/[?#].*$/, '')
  const slash = fromPath.lastIndexOf('/')
  const baseDir = slash === -1 ? '' : fromPath.slice(0, slash)
  const joined = `${baseDir}/${clean}`
  const normalized = normalizeProjectPath(joined)
  if (normalized === null) return []

  const candidates = [normalized]
  if (!/\.(ts|tsx|js|jsx)$/.test(normalized)) {
    candidates.push(`${normalized}.ts`, `${normalized}.tsx`, `${normalized}/index.ts`, `${normalized}/index.tsx`)
  } else if (normalized.endsWith('.js')) {
    candidates.push(normalized.replace(/\.js$/, '.ts'), normalized.replace(/\.js$/, '.tsx'))
  } else if (normalized.endsWith('.jsx')) {
    candidates.push(normalized.replace(/\.jsx$/, '.tsx'))
  }
  return [...new Set(candidates)]
}

/** 规范化项目内路径；`..` 越过根时返回 null。 */
export function normalizeProjectPath(path: string): string | null {
  const parts: string[] = []
  for (const part of path.replace(/\\/g, '/').split('/')) {
    if (part.length === 0 || part === '.') continue
    if (part === '..') {
      if (parts.length === 0) return null
      parts.pop()
      continue
    }
    parts.push(part)
  }
  return parts.join('/')
}

/** 1-based 行/列；offset 会被夹到文本范围内。 */
export function offsetToLineColumn(text: string, offset: number): { line: number; column: number } {
  const clamped = Math.max(0, Math.min(offset, text.length))
  const prefix = text.slice(0, clamped)
  const line = (prefix.match(/\n/g)?.length ?? 0) + 1
  const lastBreak = prefix.lastIndexOf('\n')
  return { line, column: clamped - lastBreak }
}

/** `hbot:/src/lib/reply.ts` → `src/lib/reply.ts`；其他 scheme 返回 null。 */
export function projectPathFromUri(uri: string): string | null {
  if (!uri.startsWith('hbot:')) return null
  const path = uri.slice('hbot:'.length).replace(/^\/+/, '')
  if (path.length === 0) return null
  try {
    return decodeURIComponent(path)
  } catch {
    return path
  }
}

interface LoadTypeScriptImportsOptions {
  startPath: string
  source: string
  readFile: (path: string) => Promise<string>
  register: (path: string, content: string) => void
  maxDepth?: number
  maxFiles?: number
}

/**
 * 从当前文件出发，按相对 import 递归预读依赖并注册 extra lib。
 * 依赖缺失、越界或循环都不让打开文件失败；返回已注册的项目内路径。
 */
export async function loadTypeScriptImports(options: LoadTypeScriptImportsOptions): Promise<string[]> {
  const maxDepth = options.maxDepth ?? 3
  const maxFiles = options.maxFiles ?? 64
  const loaded: string[] = []
  const seen = new Set<string>([options.startPath])

  const visit = async (path: string, source: string, depth: number): Promise<void> => {
    if (depth >= maxDepth || loaded.length >= maxFiles) return
    for (const specifier of extractRelativeImports(source)) {
      for (const candidate of resolveImportCandidates(path, specifier)) {
        if (seen.has(candidate)) continue
        seen.add(candidate)
        try {
          const content = await options.readFile(candidate)
          options.register(candidate, content)
          loaded.push(candidate)
          await visit(candidate, content, depth + 1)
          break
        } catch {
          // 候选不存在就试下一个后缀；真实 IO 错误也由调用方在顶层记录一次。
        }
      }
    }
  }

  await visit(options.startPath, options.source, 0)
  return loaded
}
