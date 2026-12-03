import { describe, expect, it } from 'vitest'

import { PROJECT_PRESETS, type ProjectPresetOption } from './project-presets'

const presetSources = import.meta.glob(
  '../../../../crates/hbot-code/templates/presets/*.json',
  { eager: true, query: '?raw', import: 'default' },
) as Record<string, string>

interface PresetFile {
  id: string
  name: string
  summary: string
}

function readPresetFiles(): Map<string, PresetFile> {
  const presets = new Map<string, PresetFile>()
  for (const raw of Object.values(presetSources)) {
    const parsed = JSON.parse(raw) as PresetFile
    presets.set(parsed.id, parsed)
  }
  return presets
}

describe('PROJECT_PRESETS', function () {
  it('列出 20 个互不重复的 Bot 类型，且每项有名称和摘要', function () {
    expect(PROJECT_PRESETS).toHaveLength(20)
    expect(new Set(PROJECT_PRESETS.map((preset) => preset.id)).size).toBe(20)
    for (const preset of PROJECT_PRESETS) {
      expect(preset.name.trim().length).toBeGreaterThan(0)
      expect(preset.summary.trim().length).toBeGreaterThan(0)
    }
  })

  it('与 templates/presets/*.json 的 id、名称、摘要逐项一致', function () {
    const source = readPresetFiles()
    const options = new Map<string, ProjectPresetOption>(
      PROJECT_PRESETS.map((preset) => [preset.id, preset]),
    )
    expect([...options.keys()].sort()).toEqual([...source.keys()].sort())
    for (const [id, preset] of source) {
      expect(options.get(id), `缺少 preset ${id}`).toEqual({
        id: preset.id,
        name: preset.name,
        summary: preset.summary,
      })
    }
  })
})
