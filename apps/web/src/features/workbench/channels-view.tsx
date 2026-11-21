/**
 * 渠道面：`bots.json` 里声明的平台入口（不含任何凭据）。
 *
 * 为什么读原文而不是新加命令：`bots.json` 是项目文件，`fs.read` 已经能读。
 * 但**判据必须与核心同口径**（`crates/hbot-rpc/src/app/runtime/config.rs` 的启动路径）：
 *
 * - 缺 `url` 的 onebot11、平台拼错、缺 `appId`/`clientSecret` 的 qq_official
 *   —— 核心报 -32002，这个 bot 根本起不来。面板原来只显示平台名并打对勾，是假绿灯。
 * - `local` 是合法的，但它不连任何平台：不能和"接上了真平台"共用一种呈现。
 * - 未知字段只告警（`_` 开头连告警都没有），所以它们只进备注，不当错误。
 *
 * 凭据（token / clientSecret）不显示、也不读值：`lib/bots-file.ts` 只判"在不在"。
 */

import { useEffect } from 'react'
import { channelCounts, parseChannels } from '../../lib/bots-file'
import type { ChannelRow } from '../../lib/bots-file'
import { useWorkspaceStore } from '../../stores/workspace-store'

/** 一条渠道的标签文案与配色：三态必须一眼能分开。 */
function stateTag(row: ChannelRow): { label: string; tone: string } {
  if (row.state === 'problem') return { label: '起不来', tone: 'bad' }
  if (row.state === 'local') return { label: '本地试跑', tone: 'neutral' }
  return { label: '就绪', tone: 'ok' }
}

/** 渠道地址那一段：缺地址要说出"缺什么"，而不是留空。 */
function addressText(row: ChannelRow): string {
  if (row.state === 'problem') return row.issue
  if (row.state === 'local') return '不连平台：local 只在本地试跑'
  return row.url
}

export function ChannelsView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const botsFile = useWorkspaceStore((state) => state.botsFile)
  const botsFileError = useWorkspaceStore((state) => state.botsFileError)
  const refreshBotsFile = useWorkspaceStore((state) => state.refreshBotsFile)

  useEffect(() => {
    if (projectRoot === null) return
    void refreshBotsFile()
  }, [projectRoot, refreshBotsFile])

  const parsed = botsFile === null ? { ok: true as const, rows: [] as ChannelRow[] } : parseChannels(botsFile)
  const rows = parsed.ok ? parsed.rows : []
  const counts = channelCounts(rows)

  return (
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">CHANNELS</div>
        <h2 className="wb-title">渠道</h2>
        <span className="wb-pill">
          {parsed.ok
            ? counts.total + ' 条声明' + (counts.problem > 0 ? '（' + counts.problem + ' 条起不来）' : '')
            : '读不出'}
        </span>
        <div className="wb-actions">
          <button className="wb-btn" type="button" onClick={() => void refreshBotsFile()} disabled={projectRoot === null}>
            重读 bots.json
          </button>
        </div>
      </header>
      {projectRoot === null ? (
        <p className="wb-empty">先打开一个项目。</p>
      ) : botsFileError !== null ? (
        <p className="wb-error">{botsFileError}</p>
      ) : !parsed.ok ? (
        <p className="wb-error">{parsed.reason}</p>
      ) : rows.length === 0 ? (
        <p className="wb-empty">
          bots.json 里没有 bot 声明。新建项目会自动写一条 local 平台条目；接真平台时把 platform 改成 onebot11
          并填 url（wss:// 或 ws://），或改成 qq_official 并填 appId / clientSecret。
        </p>
      ) : (
        <>
          <ul className="wb-list">
            {rows.map((row) => {
              const tag = stateTag(row)
              return (
                <li key={row.id.length > 0 ? row.id : String(row.index)} className="wb-item">
                  <div className="wb-item__main">
                    <span className="wb-item__name">{row.name.length > 0 ? row.name : row.id}</span>
                    <span className="wb-item__meta">
                      {row.platform}
                      {' · '}
                      {addressText(row)}
                    </span>
                    {row.state === 'problem' && row.suggestion.length > 0 ? (
                      <span className="wb-item__meta">{row.suggestion}</span>
                    ) : null}
                    {row.notes.length > 0 ? (
                      <span className="wb-item__meta">{row.notes.join('；')}</span>
                    ) : null}
                  </div>
                  <span className={'wb-tag wb-tag--' + tag.tone}>{tag.label}</span>
                </li>
              )
            })}
          </ul>
          <p className="wb-note">
            凭据（token / clientSecret）不在界面上显示；它们只在核心与 keyring 之间流动。这里只判"能不能被核心读起来"，
            与启动时同一口径：标了「起不来」的条目，点启动会报 -32002。
          </p>
        </>
      )}
    </div>
  )
}
