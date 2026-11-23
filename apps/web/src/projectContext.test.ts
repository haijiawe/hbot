import { describe, expect, it } from 'vitest'
import { displayProjectPath, projectPathKey } from './projectContext'

const verbatim = String.fromCharCode(92, 92, 63, 92)

describe('projectContext paths', () => {
  it('strips the Windows verbatim prefix for display', () => {
    expect(displayProjectPath(`${verbatim}E:\\HBot-Next\\projects\\demo`)).toBe(
      'E:\\HBot-Next\\projects\\demo',
    )
  })

  it('normalizes slash direction, trailing slashes and case for comparison', () => {
    expect(projectPathKey(`${verbatim}E:/HBot-Next/projects/demo/`)).toBe(
      projectPathKey('e:\\hbot-next\\projects\\demo'),
    )
  })

  it('does not treat different projects as the same key', () => {
    expect(projectPathKey('E:\\HBot-Next\\projects\\demo')).not.toBe(
      projectPathKey('E:\\HBot-Next\\projects\\demo2'),
    )
  })
})
