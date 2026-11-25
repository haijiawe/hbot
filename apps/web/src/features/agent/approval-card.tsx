/**
 * 审批卡片：核心把工具调用拦在审批这一步，这里只问"允许还是拒绝"。
 *
 * 与提问（`ask_user_question`）分开：审批问是非、提问问内容（AGENTS.md §10 第 3 条）。
 * `always` 的含义由核心定义 —— 规则键含规范化参数与沙箱档，不是"以后同类工具都放行"。
 *
 * 焦点管理（批次 8 ④）：卡片是 `role="alertdialog"`，一条新审批出现时把焦点移进卡片，
 * 这样键盘 / 屏幕阅读器用户不用自己 Tab 过去就能答复。**唯一的例外**：用户此刻正在某个
 * 输入框里打字（最典型的是下面的草稿框），就只让 `aria-live` 播报、不抢焦点 ——
 * 审批是异步来的，把光标从输入框里拽走会吞掉正在敲的字，代价比"少一次自动聚焦"大得多。
 */

import { type CSSProperties, useEffect, useRef, useState } from 'react'
import type { RiskLevel } from '../../generated'
import { focusIsInEditable } from '../../lib/focus-trap'
import type { ApprovalDecisionInput, PendingApproval } from '../../stores/agent-store'

const RISK_TEXT: Record<RiskLevel, string> = {
  low: '低风险',
  medium: '中风险',
  high: '高风险',
}

/**
 * 屏幕阅读器专用区域的内联样式（视觉隐藏，但留在无障碍树里）。
 *
 * 为什么不用 `styles/*.css` 里的类：批次 8 明确不许动样式表。这是 sr-only 的标准写法
 * （1px、裁剪、不换行），与 Tailwind 的 `sr-only` 等价。
 */
const SR_ONLY: CSSProperties = {
  position: 'absolute',
  width: 1,
  height: 1,
  margin: -1,
  padding: 0,
  border: 0,
  overflow: 'hidden',
  clip: 'rect(0 0 0 0)',
  whiteSpace: 'nowrap',
}

/** 参数原样展示：形状未知，序列化失败也要说清楚是什么没渲染出来。 */
function argsText(args: unknown): string {
  try {
    return JSON.stringify(args, null, 2) ?? String(args)
  } catch (error) {
    return `（参数无法序列化：${String(error)}）`
  }
}

interface ApprovalCardProps {
  approval: PendingApproval
  onAnswer: (decision: ApprovalDecisionInput, always: boolean) => void
}

export function ApprovalCard({ approval, onAnswer }: ApprovalCardProps) {
  /**
   * 「以后都按这次的动作放行」只属于**当前这个审批**（approvalId）。
   *
   * 存成 `{ id, value }` 而不是裸 `boolean`：父组件换了下一条审批时可能复用同一个组件
   * 实例（`agent-panel.tsx` 没给 key），裸布尔会让上一条的勾选态漏到下一条 ——
   * 用户以为只是批准这一条，实际发了 `always: true` 去放行**另一个工具的完整动作**，
   * 与 docs/06-ide.md §5.1「总是允许只对当前完整动作生效」相悖。
   * 这里按 id 比对，跨审批的残留值**读不到**，也就不会画出一帧错误的勾选态。
   */
  const [alwaysFor, setAlwaysFor] = useState<{ id: string; value: boolean } | null>(null)
  const always = alwaysFor !== null && alwaysFor.id === approval.approvalId ? alwaysFor.value : false
  const busy = approval.busy
  const riskText = RISK_TEXT[approval.risk]

  const cardRef = useRef<HTMLElement | null>(null)
  /** 把焦点还给"审批出现之前用户所在的位置"（例如他自己点的某个按钮）。 */
  const openerRef = useRef<HTMLElement | null>(null)
  /** 不抢焦点时的播报文案；`null` = 没有需要播报的内容（焦点已经进卡片了）。 */
  const [announcement, setAnnouncement] = useState<string | null>(null)

  // 新审批出现（换了一条也算）：没在打字就把焦点移进卡片。依赖里只有审批的身份与文案，
  // `busy` 变化不会重跑 —— 否则用户点了"批准"、按钮变禁用时焦点又被拽回卡片顶部。
  useEffect(() => {
    const card = cardRef.current
    if (card === null) return
    if (focusIsInEditable(card)) {
      // 正在输入：不移动焦点，只播报。用户敲完字自己看得到卡片，或屏幕阅读器读到这句。
      setAnnouncement(
        `收到审批请求：${approval.tool}（${riskText}）。请在 Agent 栏的审批卡片里批准或拒绝。`,
      )
      return
    }
    setAnnouncement(null)
    const active = document.activeElement
    if (active instanceof HTMLElement && active !== card) openerRef.current = active
    card.focus()
  }, [approval.approvalId, approval.tool, riskText])

  // 卡片消失（批准 / 拒绝 / 被下一条替换）时把焦点还回去。
  // 只在焦点"还留在卡片里"或"已经被浏览器丢到 body 上"时才还 —— 用户自己点去了别处
  // （例如直接去点编辑器）就不要抢，否则又是一次"光标被拽走"。
  useEffect(() => {
    const card = cardRef.current
    return () => {
      const opener = openerRef.current
      const active = document.activeElement
      const lost =
        active === null || active === document.body || (card !== null && card.contains(active))
      if (lost && opener !== null && opener.isConnected) opener.focus()
    }
  }, [])

  return (
    <article
      ref={cardRef}
      className="approval-card"
      role="alertdialog"
      // 卡片本身进 Tab 顺序没有意义（里面已有真的按钮），只要能被程序聚焦：
      // alertdialog 要求"焦点必须落在对话框内"，tabIndex=-1 正好满足且不占一站。
      tabIndex={-1}
      aria-label={`审批请求：${approval.tool}`}
    >
      {/* aria-live 区域常驻（内容为空也算"在"）：只在"不抢焦点"那条路径上填词。
          一次性插入带文字的新 live region 在部分屏幕阅读器上不播报，所以不按需挂载。 */}
      <p role="status" style={SR_ONLY}>
        {announcement ?? ''}
      </p>

      <header className="approval-card__header">
        <span className="approval-card__tool" title={approval.tool}>
          {approval.tool}
        </span>
        <span className="approval-card__risk">{riskText}</span>
      </header>

      <pre className="approval-card__args" aria-label="工具参数">
        {argsText(approval.args)}
      </pre>

      <label className="approval-card__always">
        <input
          type="checkbox"
          checked={always}
          disabled={busy}
          onChange={(event) =>
            setAlwaysFor({ id: approval.approvalId, value: event.target.checked })
          }
        />
        以后都按这次的动作放行
      </label>

      <div className="approval-card__actions">
        <button
          type="button"
          className="button button--primary"
          disabled={busy}
          onClick={() => onAnswer('approve', always)}
          aria-label={`批准 ${approval.tool}`}
        >
          批准
        </button>
        <button
          type="button"
          className="button"
          disabled={busy}
          onClick={() => onAnswer('deny', always)}
          aria-label={`拒绝 ${approval.tool}`}
        >
          拒绝
        </button>
      </div>
    </article>
  )
}
