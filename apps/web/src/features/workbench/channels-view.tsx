/**
 * 渠道面：`bots.json` 里声明的平台入口（不含任何凭据）。
 *
 * 为什么读原文而不是新加命令：`bots.json` 是项目文件，`fs.read` 已经能读。
 * 但**判据必须与核心同口径**（`crates/hbot-rpc/src/app/runtime/config/` 的启动路径）：
 *
 * - 缺 `url` 的 onebot11、平台拼错、缺 `appId`/`clientSecret`/`token`/`port` 的平台、
 *   缺 `customBot` 的 custom —— 核心报 -32002，这个 bot 根本起不来。面板原来只显示平台名并打对勾，是假绿灯。
 * - `local` 是合法的，但它不连任何平台：不能和"接上了真平台"共用一种呈现。
 * - 未知字段只告警（`_` 开头连告警都没有），所以它们只进备注，不当错误。
 *
 * 凭据（token / clientSecret）不显示、也不读值：`lib/bots-file.ts` 只判"在不在"。
 *
 * 条数三态（docs/pitfalls.md 153）：`botsFile === null` 有三层含义 —— 还没读、
 * 读失败、项目没打开。把"还没读"当成空文件数出来就是"0 条声明"这句假话，
 * 所以只有这一轮 `fs.read` 落地（`settled`）之后才敢数。
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { channelCounts, parseChannels } from '../../lib/bots-file'
import type { ChannelRow } from '../../lib/bots-file'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { ChannelEditor } from './channel-editor'
import { BoundaryNote } from './boundary-note'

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
  return row.detail.length > 0 ? row.detail : row.url
}

export function ChannelsView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const botsFile = useWorkspaceStore((state) => state.botsFile)
  const botsFileError = useWorkspaceStore((state) => state.botsFileError)
  const refreshBotsFile = useWorkspaceStore((state) => state.refreshBotsFile)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const refreshBots = useRunStore((state) => state.refresh)
  const [editing, setEditing] = useState<string | null>(null)
  // 这一轮 `fs.read` 是给哪个项目读的：与 `projectRoot` 相等才算「读完了」。
  const [settledRoot, setSettledRoot] = useState<string | null>(null)
  // 换项目时旧请求可能比新的晚回来：只让最后一次收尾（否则会把旧项目的"读完"贴到新项目上）。
  const seq = useRef(0)

  const load = useCallback(async () => {
    if (projectRoot === null) {
      setSettledRoot(null)
      return
    }
    const mine = ++seq.current
    setSettledRoot(null)
    // `refreshBotsFile` 自己 catch 并写 `botsFileError`，不会抛出（store 内已兜住）。
    try {
      await refreshBotsFile()
    } finally {
      if (seq.current === mine) setSettledRoot(projectRoot)
    }
  }, [projectRoot, refreshBotsFile])

  useEffect(() => {
    void load()
  }, [load])

  const settled = projectRoot !== null && settledRoot === projectRoot
  const parsed = botsFile === null ? null : parseChannels(botsFile)
  const rows = parsed !== null && parsed.ok ? parsed.rows : []
  const counts = channelCounts(rows)
  const readFailed = botsFileError !== null || (settled && parsed === null) || (parsed !== null && !parsed.ok)

  const pill =
    projectRoot === null
      ? '未打开项目'
      : !settled
        ? '—'
        : readFailed
          ? '读不出'
          : counts.total + ' 条声明' + (counts.problem > 0 ? '（' + counts.problem + ' 条起不来）' : '')

  return (
    <div className="wb-page wb-page--embedded">
      <header className="wb-head">
        <div className="wb-eyebrow">CHANNELS</div>
        <h2 className="wb-title">渠道</h2>
        <span className="wb-pill">{pill}</span>
        <div className="wb-actions">
          <button
            className="wb-btn"
            type="button"
            onClick={() => void load()}
            disabled={projectRoot === null || !settled}
          >
            重读 bots.json
          </button>
        </div>
      </header>
      {projectRoot === null ? null : <BoundaryNote active="channel" />}
      {projectRoot === null ? (
        <>
          <p className="wb-empty">先打开一个项目。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => showProjectDialog('open')}>
              打开项目…
            </button>
          </div>
        </>
      ) : !settled ? (
        <p className="wb-empty" role="status">
          正在读 bots.json…
        </p>
      ) : botsFileError !== null ? (
        <>
          <p className="wb-error" role="alert">
            {botsFileError}
          </p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => void load()}>
              重试
            </button>
          </div>
        </>
      ) : parsed === null ? (
        <>
          <p className="wb-error" role="alert">
            bots.json 读完了但没有内容：文件可能是空的，也可能刚被别处改掉。
          </p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => void load()}>
              重试
            </button>
          </div>
        </>
      ) : !parsed.ok ? (
        <>
          <p className="wb-error" role="alert">
            {parsed.reason}
          </p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => void load()}>
              重试
            </button>
          </div>
        </>
      ) : rows.length === 0 ? (
        <>
          <p className="wb-empty">
            bots.json 里没有 bot 声明。新建项目会自动写一条 local 平台条目；接真平台时按平台目录填 onebot11 /
            qq_official / 飞书 / 钉钉 等字段；custom 要填 customBot，并在 .hbot/custom-bots/&lt;id&gt;/ 放清单。
          </p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => void openFile('bots.json')}>
              打开 bots.json
            </button>
          </div>
        </>
      ) : (
        <>
          {editing !== null ? (
            <ChannelEditor
              botId={editing}
              onCancel={() => setEditing(null)}
              onSaved={() => {
                setEditing(null)
                void load()
                void refreshBots()
              }}
            />
          ) : null}
          {counts.problem === rows.length ? (
            <>
              <p className="wb-error" role="alert">
                这 {rows.length} 条声明都起不来：核心启动时会逐条报 -32002，一个 bot 都连不上。按下面每行的
                「怎么改」改完，再点「重读 bots.json」。
              </p>
              <div className="wb-actions">
                <button className="wb-btn" type="button" onClick={() => void openFile('bots.json')}>
                  打开 bots.json
                </button>
              </div>
            </>
          ) : null}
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
                    {row.notes.length > 0 ? <span className="wb-item__meta">{row.notes.join('；')}</span> : null}
                  </div>
                  <div className="wb-actions">
                    {row.id.length > 0 ? (
                      <button
                        type="button"
                        className="wb-btn"
                        onClick={() => setEditing(row.id)}
                        disabled={editing === row.id}
                      >
                        {editing === row.id ? '正在编辑' : '编辑接入'}
                      </button>
                    ) : null}
                    <span className={'wb-tag wb-tag--' + tag.tone}>{tag.label}</span>
                  </div>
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
