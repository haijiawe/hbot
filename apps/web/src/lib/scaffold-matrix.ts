/**
 * 12 个通用模块 × 7 个模板的实现深度矩阵。
 * 交接自 D:\Downloads\Mino-Bot\assets\botdocs.js 的 SCAFFOLD_MATRIX，
 * 逐字来自 bot-starter-kit 的 docs/scaffold-matrix.md。
 *
 * 保留 19 种描述性形态，不压成三态：用户点开一个模板要能看到
 * 「留了 TODO」「用便宜档」「预算即风控」这些差别，而不只是"有/没有"。
 */

export const TEMPLATE_LABELS = [
  '01 chat', '02 agent', '03 community', '04 embedded', '05 realtime', '06 stream', '07 node',
]

export const MATRIX_ROWS: ReadonlyArray<readonly [string, readonly string[]]> = [
  ['manifest 描述', ['已实现', '已实现', '已实现', '已实现', '已实现', '已实现', '已实现']],
  ['运行时三端点', ['已实现', '已实现', '已实现', '已实现', '已实现', '已实现', '已实现']],
  ['归一化事件入口', ['已实现', '已实现', '已实现', '已实现', '已实现', '已实现', '已实现']],
  ['预算与熔断', ['已实现', '已实现（步数为主）', '已实现', '已实现', '已实现', '已实现', '已实现']],
  ['幂等键', ['留接口', '留接口', '留接口', '留接口', '留接口', '留接口', '留接口']],
  ['会话记忆', ['留接口', '留接口', '留接口', '留接口', '留接口', '留接口', '留接口']],
  ['工具调用（MCP）', ['声明了 scope', '本地注册表', '无', '声明了 scope', '无', '无', '无']],
  ['模型网关', ['留了 TODO', '留了 TODO', '留了 TODO', '留了 TODO', '留了 TODO', '用便宜档', '留了 TODO']],
  ['结构化输出', ['blocks', 'blocks + 步骤轨迹', 'meta', 'meta + 品牌', 'action + 理由', '文本摘要', 'blocks']],
  ['追踪与计费', ['usage', 'usage + steps', 'usage', 'usage + 租户', 'usage + tick', 'usage', 'usage']],
  ['风控与限速', ['—', '预算即风控', '词表 + 限速', '配额', '—', '采样', '—']],
  ['冒烟夹具', ['有', '有', '有', '有', '有', '有', '有']],
]

export type CellTone = 'ok' | 'stub' | 'none'

/** 视觉档位只作颜色提示，文案保留原描述。 */
export function cellTone(text: string): CellTone {
  if (text === '已实现' || text === '有') return 'ok'
  if (/留接口|声明|本地注册表|TODO|预算即风控|词表|配额|采样|blocks|meta|usage|action|文本摘要|便宜档/.test(text)) return 'stub'
  return 'none'
}
