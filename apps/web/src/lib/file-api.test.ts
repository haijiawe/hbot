/** Explorer 写操作的纯函数部分：路径预检与默认落点。 */

import { describe, expect, it } from 'vitest'
import { defaultCreatePath, projectPathError } from './file-api'

describe('projectPathError', () => {
  it('拒绝空路径、绝对路径、.. 和空目录名', () => {
    expect(projectPathError('')).toBe('路径不能为空')
    expect(projectPathError('/etc/passwd')).toBe('请使用项目内相对路径，不要用绝对路径')
    expect(projectPathError('C:\\work\\a.ts')).toBe('请使用项目内相对路径，不要用绝对路径')
    expect(projectPathError('src/../a.ts')).toBe('路径不能包含 `..`')
    expect(projectPathError('src//a.ts')).toBe('路径里不能有空目录名')
  })

  it('拒绝运行数据与生成物', () => {
    expect(projectPathError('.hbot/studio.json')).toBe('`.hbot/` 是运行数据，不能当源码文件')
    expect(projectPathError('hbot.d.ts')).toBe('`hbot.d.ts` 由核心生成，不能手改')
  })

  it('普通相对路径通过，反斜杠归一成斜杠', () => {
    expect(projectPathError('src\\features\\a.ts')).toBeNull()
  })
})

describe('defaultCreatePath', () => {
  it('目录为空时落在项目根，目录非空时接上目录', () => {
    expect(defaultCreatePath('')).toBe('')
    expect(defaultCreatePath('src')).toBe('src/')
  })

  it('保留用户输入的名称，并清掉目录末尾多余斜杠', () => {
    expect(defaultCreatePath('src/features/', 'new.ts')).toBe('src/features/new.ts')
  })
})
