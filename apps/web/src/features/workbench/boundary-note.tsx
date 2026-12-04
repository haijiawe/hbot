import '../../styles/boundary.css'

/** 配置归属：把「宿主 / 项目清单 / 当前 Bot / 渠道 / 本会话」放在同一条线上。 */
export type BoundaryLayer = 'host' | 'manifest' | 'bot' | 'channel' | 'conversation'

const LAYERS: readonly { id: BoundaryLayer; label: string; detail: string }[] = [
  { id: 'host', label: '宿主', detail: '全局模型 / 沙箱' },
  { id: 'manifest', label: '项目清单', detail: '能力声明 / 授权' },
  { id: 'bot', label: '当前 Bot', detail: '人设 / 模型覆盖' },
  { id: 'channel', label: '渠道', detail: '平台连接' },
  { id: 'conversation', label: '本会话', detail: '功能包覆盖' },
]

const NOTES: Record<BoundaryLayer, string> = {
  host: '宿主设置管这台机器的全局模型、沙箱与外观；Bot 本体是当前 Bot 的覆盖；项目清单由项目内所有 Bot 共享；渠道只负责平台连接。',
  manifest:
    '这些声明属于项目清单，项目内所有 Bot 共享；Bot 默认只影响当前 Bot；宿主设置管这台机器的模型/沙箱；渠道只负责连接，不授予能力。',
  bot: '宿主设置管这台机器的全局模型/沙箱；hbot.json 管项目级能力声明，所有 Bot 共享；本页只改当前 Bot 的入口、人设、模型覆盖、知识与工具；平台连接在「渠道」面。',
  channel:
    '渠道只回答这个 Bot 接到哪个平台、用什么连接参数；能力声明在「能力」面，人设与模型覆盖在「Bot 本体」，全局模型/沙箱在「宿主设置」。',
  conversation:
    '覆盖只作用于本会话；没有覆盖时依次跟随 Bot 默认、项目清单默认。这里不是聊天记录，消息正文在「观测」的运行日志里。',
}

export function BoundaryNote({ active }: { active: BoundaryLayer }) {
  return (
    <aside className="wb-boundary" aria-label="配置归属与优先级">
      <div className="wb-boundary__layers">
        {LAYERS.map((layer) => (
          <span
            key={layer.id}
            className={layer.id === active ? 'wb-tag wb-tag--on' : 'wb-tag'}
            data-active={layer.id === active}
          >
            {layer.label} · {layer.detail}
          </span>
        ))}
      </div>
      <p className="wb-note">{NOTES[active]}</p>
    </aside>
  )
}
