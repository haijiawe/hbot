/**
 * Agent 栏的建议入口：把"这个项目现在最值得问什么"变成几条可点的短句。
 *
 * 为什么要有它：Agent 栏此前只有一块空 textarea，新用户不知道该问什么，只能自己编一句
 * 含糊的话（"帮我看看"），Agent 于是也只能给含糊的回答。建议项把项目现状（健康检查
 * 未通过项、入口路径、已声明能力）直接编进 prompt —— 用户点一下就有具体上下文。
 *
 * 三条口径：
 * 1. **只给 prompt 文本，不发命令**：点击后填进输入框，用户还能改；不替他发送。
 * 2. **不承诺 Agent 能做没实现的事**：prompt 只描述"读文件、说清楚、给修复动作"，
 *    不写"请你自动改好"（Agent 的写入走 Diff 审批，见 AGENTS.md §0.10）。
 * 3. **最多三条**：一屏能读完；没有可说的项目信息时返回空数组，界面就不显示建议区。
 */

import type { HealthItem } from './bot-health'

export interface AgentSuggestion {
  id: string
  /** 按钮上的短句（≤ 12 字左右）。 */
  label: string
  /** 点下去填进输入框的完整 prompt。 */
  prompt: string
}

export interface SuggestionInput {
  /** 入口文件相对路径；空串 = 清单没声明。 */
  entryPath: string
  health: readonly HealthItem[]
  /** 已声明的能力中文名（来自能力面同一份行数据）。 */
  capabilities: readonly string[]
}

/** 建议上限：三条之后界面变成信息墙，反而没人看。 */
export const MAX_SUGGESTIONS = 3

const STATE_TEXT: Readonly<Record<HealthItem['state'], string>> = {
  ok: '通过',
  warn: '有隐患',
  todo: '未完成',
}

/**
 * 生成建议。只有"健康检查里有不通过项"这一条会排在最前 —— 那是用户最可能卡住的地方。
 */
export function agentSuggestions(input: SuggestionInput): AgentSuggestion[] {
  const { entryPath, health, capabilities } = input
  const suggestions: AgentSuggestion[] = []
  const blocked = health.filter((item) => item.state !== 'ok')

  if (blocked.length > 0) {
    const lines = blocked.map((item) => '- [' + STATE_TEXT[item.state] + '] ' + item.label + '：' + item.detail)
    suggestions.push({
      id: 'health',
      label: '为什么还启动不了？',
      prompt:
        '这个 bot 还没准备好。先读项目清单和入口，逐条说明下面每一项要怎么修，' +
        '并告诉我改哪个文件、大概改哪一段；改之前先给我看计划，不要直接写。' +
        (entryPath.length > 0 ? '入口是 ' + entryPath + '。' : '') +
        (lines.length > 0 ? '未通过项：' + lines.join('；') : ''),
    })
  }

  if (entryPath.length > 0) {
    suggestions.push({
      id: 'hooks',
      label: '入口的钩子怎么用',
      prompt:
        '读一下 ' + entryPath + '，说明里面每个导出的钩子分别在什么时候被调用、ctx 上有哪些字段可用，' +
        '以及哪些错误分支没有处理。只解释，不要改文件。',
    })
  }

  if (capabilities.length > 0) {
    suggestions.push({
      id: 'capabilities',
      label: '能力用对了吗',
      prompt:
        '这个项目在 hbot.json 里声明了这些能力：' + capabilities.join('、') + '。' +
        (entryPath.length > 0 ? '检查 ' + entryPath + ' 里的用法：' : '检查代码里的用法：') +
        '有没有"声明了却没用到"，以及"用了却没声明"（后者运行时会被拒绝）。只列清单，不要改文件。',
    })
  }

  if (suggestions.length === 0) {
    suggestions.push({
      id: 'start',
      label: '从哪开始改',
      prompt: '先读项目清单和入口文件，告诉我这个 bot 现在能做什么、下一步最值得改的一件事是什么。只解释，不要改文件。',
    })
  }

  return suggestions.slice(0, MAX_SUGGESTIONS)
}
