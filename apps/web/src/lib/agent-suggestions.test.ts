/**
 * Agent 建议项的回归测试。
 *
 * 两条口径必须钉住：① 建议只编 prompt、不发命令；② 最多三条（一屏读完）。
 * 判据里最容易退化的地方是"未通过项有没有真的进 prompt" —— 那样建议就成了空话。
 */

import { describe, expect, it } from 'vitest'
import { agentSuggestions, MAX_SUGGESTIONS, type AgentSuggestion } from './agent-suggestions'
import type { HealthItem } from './bot-health'

function item(id: string, state: HealthItem['state'], detail: string): HealthItem {
  return { id, label: 'L-' + id, state, detail, goto: null }
}

function ids(suggestions: AgentSuggestion[]): string[] {
  return suggestions.map((suggestion) => suggestion.id)
}

describe('agentSuggestions', function () {
  it('有未通过项时第一条就是"为什么还启动不了"，并把明细编进 prompt', function () {
    const suggestions = agentSuggestions({
      entryPath: 'src/main.ts',
      health: [item('manifest', 'ok', '清单可用'), item('bots', 'todo', '在项目根的 bots.json 里加一条')],
      capabilities: [],
    })
    const first = suggestions[0]
    expect(first?.id).toBe('health')
    expect(first?.prompt).toContain('bots.json')
    expect(first?.prompt).toContain('src/main.ts')
    // 只说"看计划"，不承诺自动改：Agent 的写入必须走 Diff 审批。
    expect(first?.prompt).toContain('不要直接写')
  })

  it('全部通过时不出现"启动不了"那条，改为解释钩子与能力', function () {
    const suggestions = agentSuggestions({
      entryPath: 'src/main.ts',
      health: [item('manifest', 'ok', '清单可用')],
      capabilities: ['状态 KV'],
    })
    expect(ids(suggestions)).toEqual(['hooks', 'capabilities'])
  })

  it('没有任何项目信息时给一条"从哪开始"的兜底建议', function () {
    const suggestions = agentSuggestions({ entryPath: '', health: [], capabilities: [] })
    expect(ids(suggestions)).toEqual(['start'])
    expect(suggestions[0]?.prompt).toContain('不要改文件')
  })

  it('最多三条，多的截掉', function () {
    const suggestions = agentSuggestions({
      entryPath: 'src/main.ts',
      health: [item('a', 'warn', 'x'), item('b', 'todo', 'y')],
      capabilities: ['a', 'b', 'c'],
    })
    expect(suggestions).toHaveLength(MAX_SUGGESTIONS)
    expect(MAX_SUGGESTIONS).toBe(3)
  })

  it('能力名会原样进 prompt（用户照着它核对清单）', function () {
    const suggestions = agentSuggestions({
      entryPath: 'src/main.ts',
      health: [],
      capabilities: ['定时器', '后台作业'],
    })
    const capabilities = suggestions.find((suggestion) => suggestion.id === 'capabilities')
    expect(capabilities?.prompt).toContain('定时器')
    expect(capabilities?.prompt).toContain('后台作业')
  })
})
