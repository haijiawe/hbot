/**
 * H-05 第 3 项：应用 Diff 后编译出的新错误，自动回灌给 Agent 的请求文本。
 *
 * 单独成文件是为了让这段只在真正需要自动修复时才加载，不占首屏预算。
 */
import { AGENT_DIFF_RULE } from './agent-requests'
import { agentLocation } from './diagnostic-text'
import type { Diagnostic } from './ipc'

/**
 * 只列"这次应用碰过的文件里、应用前没有的"错误：把旧问题一起塞进来会让模型顺手改
 * 用户没动过的地方；把其它文件的错误塞进来会让"一轮内修复"变成全项目重构。
 * `attempt` 从 1 开始，最多 2，让模型知道还有没有下一次。
 */
export function autoRepairPrompt(
  items: readonly Diagnostic[],
  attempt: number,
): string {
  const lines = [
    `刚接受完上一轮 Diff，编译在改动过的文件里报出 ${items.length} 个新错误（自动回灌第 ${attempt}/2 轮）。`,
    '请只修下面这些错误；不要改无关文件，也不要把旧问题一起重构。',
    AGENT_DIFF_RULE,
    '',
    '新错误：',
    ...items.map(
      (item, index) =>
        `${index + 1}. ${agentLocation(item)} ${item.code ?? '(无错误码)'} —— ${item.message}`,
    ),
  ]
  return lines.join('\n')
}
