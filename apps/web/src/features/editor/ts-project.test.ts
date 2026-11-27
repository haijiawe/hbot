import { describe, expect, it } from 'vitest'
import {
  extractRelativeImports,
  loadTypeScriptImports,
  offsetToLineColumn,
  projectPathFromUri,
  resolveImportCandidates,
} from './ts-project'

describe('ts-project', () => {
  it('只抓相对 import / export-from / 动态 import，不抓包名', () => {
    const source = [
      "import { defineBot } from 'hbot'",
      "import { buildReply } from './lib/reply'",
      "import './side-effect'",
      "export { helper } from '../shared/helper'",
      "const lazy = import('./lazy')",
    ].join('\n')

    expect(extractRelativeImports(source)).toEqual([
      './lib/reply',
      './side-effect',
      '../shared/helper',
      './lazy',
    ])
  })

  it('解析候选路径，越出项目根返回空', () => {
    expect(resolveImportCandidates('src/main.ts', './lib/reply')).toEqual([
      'src/lib/reply',
      'src/lib/reply.ts',
      'src/lib/reply.tsx',
      'src/lib/reply/index.ts',
      'src/lib/reply/index.tsx',
    ])
    expect(resolveImportCandidates('src/main.ts', '../../outside')).toEqual([])
    expect(resolveImportCandidates('src/main.ts', './lib/reply.js')).toContain('src/lib/reply.ts')
  })

  it('按相对 import 递归预读，缺失/循环不抛错', async () => {
    const files = new Map([
      ['src/main.ts', "import { a } from './lib/a'"],
      ['src/lib/a.ts', "import { b } from './b'\nimport { missing } from './missing'"],
      ['src/lib/b.ts', "import { a } from './a'"],
    ])
    const registered: string[] = []

    const loaded = await loadTypeScriptImports({
      startPath: 'src/main.ts',
      source: files.get('src/main.ts') ?? '',
      readFile: async (path) => {
        const content = files.get(path)
        if (content === undefined) throw new Error(`missing ${path}`)
        return content
      },
      register: (path) => registered.push(path),
    })

    expect(loaded).toEqual(['src/lib/a.ts', 'src/lib/b.ts'])
    expect(registered).toEqual(loaded)
  })

  it('offset 换算 1-based 行列', () => {
    expect(offsetToLineColumn('ab\ncd', 0)).toEqual({ line: 1, column: 1 })
    expect(offsetToLineColumn('ab\ncd', 3)).toEqual({ line: 2, column: 1 })
    expect(offsetToLineColumn('ab\ncd', 99)).toEqual({ line: 2, column: 3 })
  })

  it('只接受 hbot scheme，并能解码路径', () => {
    expect(projectPathFromUri('hbot:/src/lib/reply.ts')).toBe('src/lib/reply.ts')
    expect(projectPathFromUri('file:///src/lib/reply.ts')).toBeNull()
    expect(projectPathFromUri('hbot:')).toBeNull()
  })
})
