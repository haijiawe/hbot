/**
 * 能力面：清单里声明了什么、授权了什么、以及"还没到装配"这件事。
 *
 * 三层必须分开写，混在一起就是假绿灯（ADR-0005）：
 *
 * 1. **声明**（`capabilities`）：`hbot.json` 里写了"我要哪类能力"。这一层是可以离线判的。
 * 2. **授权**（`permissions`）：能碰哪些对外的东西（HTTP 主机、设备子能力）。
 *    设备**不在** `capabilities` 里 —— `crates/hbot-code/src/manifest.rs` 的 Capabilities
 *    是 `deny_unknown_fields` 的，把 device 写进 capabilities 会让整个项目加载失败。
 * 3. **装配**（运行时）：宿主有没有真的接上模型/设备。界面拿不到，所以只能写"不知道"，
 *    不能显示成已就绪。
 *
 * 每一行都带上"这条声明来自哪个字段"，用户才能拿着它去改 `hbot.json`。
 *
 * `manifest === null` 是"还没读/读失败"，不是"一条都没声明"（docs/pitfalls.md 153）：
 * 后者是清单读到了、但 `capabilities` 全空，两者给的下一步完全不同，不能合并。
 */

import { lazy, Suspense, useEffect, useState } from 'react'
import '../../styles/capabilities.css'
import { dispatch } from '../../lib/ipc'
import type { BotManifestSaveResult } from '../../lib/ipc'
import type { CapabilityRow } from '../../lib/bot-manifest'
import { getBotProfile } from '../../lib/hub-api'
import { useRunStore } from '../../stores/run-store'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { ManifestEditor } from './manifest-editor'
import { BoundaryNote } from './boundary-note'

const LazyCapabilitiesCatalog = lazy(async () => ({
  default: (await import('./capabilities-catalog')).CapabilitiesCatalog,
}))

type CatalogTab = 'declared' | 'features' | 'defaults' | 'plugins' | 'platforms' | 'tools'

const TAB_LABELS: Record<CatalogTab, string> = {
  declared: '声明与授权',
  features: '项目功能包',
  defaults: 'Bot 默认',
  plugins: '运行时插件',
  platforms: '平台目录',
  tools: 'Agent 工具',
}

/** 设备子能力的展示名（核心的 5 个 snake_case 值，`crates/hbot-core/src/device.rs:35-48`）。 */
const DEVICE_LABELS: Record<string, string> = {
  screen: '截图',
  ocr: '读屏文字',
  input: '键鼠注入',
  window: '窗口操作',
  clipboard: '剪贴板',
}

/** 一行能力：名字、声明标记、字段来源。声明项没有参数时只显示字段，不补一个空冒号。 */
function CapabilityLine({ row }: { row: CapabilityRow }) {
  return (
    <div className={row.declared ? 'wb-cap wb-cap--on' : 'wb-cap'}>
      <span className="wb-cap__name">{row.label}</span>
      <span className={row.declared ? 'wb-tag wb-tag--on' : 'wb-tag'}>{row.declared ? '声明' : '未声明'}</span>
      <span className="wb-cap__detail">
        {row.declared
          ? row.detail.length > 0
            ? row.source + '：' + row.detail
            : row.source
          : 'hbot.json 里没有 ' + (row.source.length > 0 ? row.source : row.id)}
      </span>
    </div>
  )
}

export function CapabilitiesView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const manifest = useWorkspaceStore((state) => state.manifest)
  const manifestError = useWorkspaceStore((state) => state.manifestError)
  const refreshManifest = useWorkspaceStore((state) => state.refreshManifest)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const runBotId = useRunStore((state) => state.botId)
  const bots = useRunStore((state) => state.bots)
  const botId = runBotId !== '' ? runBotId : (bots[0]?.botId ?? '')
  const [tab, setTab] = useState<CatalogTab>('declared')
  const [editor, setEditor] = useState<{
    capabilities: Record<string, unknown>
    permissions: Record<string, unknown>
    baseHash: string | null
  } | null>(null)
  const [editBusy, setEditBusy] = useState(false)
  const [editError, setEditError] = useState<string | null>(null)
  const [saveNotice, setSaveNotice] = useState<string | null>(null)
  const [catalogRefresh, setCatalogRefresh] = useState(0)

  async function beginEdit() {
    if (botId === '') {
      setEditError('当前项目还没有可用的 Bot，无法确定清单保存目标。')
      return
    }
    setEditBusy(true)
    setEditError(null)
    setSaveNotice(null)
    try {
      const [file, profile] = await Promise.all([
        dispatch({ type: 'fs.read', path: 'hbot.json' }),
        getBotProfile(botId),
      ])
      let raw: unknown
      try {
        raw = JSON.parse(file.content)
      } catch (cause: unknown) {
        throw new Error(`hbot.json 不是合法 JSON：${String(cause)}`)
      }
      if (typeof raw !== 'object' || raw === null || Array.isArray(raw)) {
        throw new Error('hbot.json 顶层必须是对象。')
      }
      const root = raw as Record<string, unknown>
      const objectOf = (value: unknown): Record<string, unknown> =>
        typeof value === 'object' && value !== null && !Array.isArray(value) ? (value as Record<string, unknown>) : {}
      setEditor({
        capabilities: objectOf(root.capabilities),
        permissions: objectOf(root.permissions),
        baseHash: profile.manifestHash,
      })
    } catch (cause: unknown) {
      setEditError(cause instanceof Error ? cause.message : String(cause))
    } finally {
      setEditBusy(false)
    }
  }

  function finishEdit(result: BotManifestSaveResult) {
    setEditor(null)
    setSaveNotice(
      result.restartRequired
        ? `已保存 ${result.manifestHash.slice(0, 8)}；Bot 正在运行，停止后重新启动才会使用新清单。`
        : '已保存；清单已通过核心校验，下次启动使用新声明。',
    )
    void refreshManifest()
  }

  useEffect(() => {
    if (projectRoot === null) return
    void refreshManifest()
  }, [projectRoot, refreshManifest])

  const declared = manifest === null ? [] : manifest.capabilities.filter((row) => row.declared)
  const undeclared = manifest === null ? [] : manifest.capabilities.filter((row) => !row.declared)
  const granted = manifest === null ? null : manifest.device
  const pill =
    projectRoot === null
      ? '未打开项目'
      : manifest === null
        ? manifestError !== null
          ? '读不出'
          : '—'
        : declared.length + ' / ' + manifest.capabilities.length + ' 已声明'

  return (
    <div className="wb-capabilities">
      <BoundaryNote active="manifest" />
      <div className="wb-capabilities__toolbar">
        <span className="wb-pill">{tab === 'declared' ? pill : tab === 'defaults' ? '当前 Bot 共享' : '只读目录'}</span>
        <div className="wb-actions">
          {tab === 'declared' ? (
            <>
              <button
                className="wb-btn"
                type="button"
                onClick={() => {
                  setSaveNotice(null)
                  void refreshManifest()
                }}
              >
                重读清单
              </button>
              <button
                className="wb-btn wb-btn--primary"
                type="button"
                onClick={() => void beginEdit()}
                disabled={projectRoot === null || manifest === null || editBusy || editor !== null}
                title={botId === '' ? '当前项目没有 Bot' : '编辑 hbot.json 的 capabilities / permissions'}
              >
                {editBusy ? '读取清单…' : '编辑声明与授权'}
              </button>
            </>
          ) : (
            <button
              className="wb-btn"
              type="button"
              disabled={projectRoot === null}
              onClick={() => setCatalogRefresh((token) => token + 1)}
            >
              {tab === 'defaults' ? '刷新默认' : '刷新目录'}
            </button>
          )}
        </div>
      </div>
      {editError !== null ? (
        <p className="wb-error" role="alert">
          {editError}
        </p>
      ) : null}
      {saveNotice !== null ? <p className="wb-note wb-note--ok">{saveNotice}</p> : null}
      <nav className="wb-tabs" aria-label="能力分类">
        {(Object.keys(TAB_LABELS) as CatalogTab[]).map((item) => (
          <button
            key={item}
            type="button"
            className={item === tab ? 'wb-tab wb-tab--active' : 'wb-tab'}
            aria-pressed={item === tab}
            onClick={() => setTab(item)}
            disabled={(projectRoot === null && item !== 'declared') || (item === 'defaults' && botId === '')}
            title={
              projectRoot === null && item !== 'declared'
                ? '先打开项目再读目录'
                : item === 'defaults' && botId === ''
                  ? '当前项目还没有可用的 Bot'
                  : undefined
            }
          >
            {TAB_LABELS[item]}
          </button>
        ))}
      </nav>
      {projectRoot === null ? (
        <>
          <p className="wb-empty">先打开一个项目。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => showProjectDialog('open')}>
              打开项目…
            </button>
          </div>
        </>
      ) : tab !== 'declared' ? (
        <Suspense
          fallback={
            <p className="wb-empty" role="status">
              正在加载目录…
            </p>
          }
        >
          <LazyCapabilitiesCatalog tab={tab} botId={botId} refreshToken={catalogRefresh} />
        </Suspense>
      ) : manifest === null && manifestError !== null ? (
        // 核心对坏清单是整体拒绝加载（deny_unknown_fields / 超限），这里必须报原因而不是显示"未声明"。
        <>
          <p className="wb-error" role="alert">
            {manifestError}
          </p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => void openFile('hbot.json')}>
              打开 hbot.json
            </button>
          </div>
        </>
      ) : manifest === null ? (
        <p className="wb-empty" role="status">
          正在读 hbot.json…
        </p>
      ) : editor !== null ? (
        <ManifestEditor
          botId={botId}
          baseHash={editor.baseHash}
          capabilities={editor.capabilities}
          permissions={editor.permissions}
          onSaved={finishEdit}
          onCancel={() => setEditor(null)}
        />
      ) : (
        <>
          {manifestError !== null ? (
            <p className="wb-error" role="alert">
              {manifestError}
            </p>
          ) : null}
          {declared.length === 0 ? (
            <>
              <p className="wb-empty">
                hbot.json 里一条能力都没声明：ctx.state.kv / ctx.ai / ctx.sql / ctx.jobs / ctx.timer / ctx.session
                调了都会命中 HBOT_*_NOT_DECLARED。下面「未声明」里逐行给出字段名（设备能力在
                permissions.device），想用哪一项就照那一行补上，再点「重读清单」。
              </p>
              <div className="wb-actions">
                <button className="wb-btn" type="button" onClick={() => void openFile('hbot.json')}>
                  打开 hbot.json
                </button>
              </div>
            </>
          ) : null}
          <section className="wb-card" aria-label="能力声明">
            <div className="wb-card__title">声明（capabilities）</div>
            <p className="wb-note">
              已声明 {declared.length} 项，未声明 {undeclared.length} 项。声明只说明清单写了什么，不等于运行时可用。
            </p>
            {declared.length > 0 ? (
              <div className="wb-cap-list">
                {declared.map((row) => (
                  <CapabilityLine key={row.id} row={row} />
                ))}
              </div>
            ) : null}
            {undeclared.length > 0 ? (
              <details className="wb-cap-missing">
                <summary>
                  <span>未声明 {undeclared.length} 项</span>
                  <span className="wb-cap-missing__hint">展开看缺什么</span>
                </summary>
                <div className="wb-cap-list">
                  {undeclared.map((row) => (
                    <CapabilityLine key={row.id} row={row} />
                  ))}
                </div>
              </details>
            ) : null}
          </section>
          <section className="wb-card" aria-label="授权">
            <div className="wb-card__title">授权（permissions）</div>
            <div className="wb-cap-list">
              <div className="wb-cap">
                <span className="wb-cap__name">HTTP 主机</span>
                <span className={manifest.httpHosts.length > 0 ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {manifest.httpHosts.length > 0 ? '已授权' : '未授权'}
                </span>
                <span className="wb-cap__detail">
                  {manifest.httpHosts.length === 0
                    ? 'permissions.http 是空数组：fetch 只能打这个列表里的主机'
                    : manifest.httpHosts.join('、')}
                </span>
              </div>
              <div className="wb-cap">
                <span className="wb-cap__name">设备子能力</span>
                <span className={granted !== null && granted.sub.length > 0 ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {granted !== null && granted.sub.length > 0 ? '已授权' : '未授权'}
                </span>
                <span className="wb-cap__detail">
                  {granted === null || granted.sub.length === 0
                    ? 'permissions.device.sub 为空或没写：ctx.device.* 一律 HBOT_DEVICE_NOT_DECLARED'
                    : granted.sub.map((sub) => DEVICE_LABELS[sub] ?? sub).join('、')}
                </span>
              </div>
              <div className="wb-cap">
                <span className="wb-cap__name">设备可操作的应用</span>
                <span className={granted !== null && granted.apps.length > 0 ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {granted !== null && granted.apps.length > 0 ? '已授权' : '未授权'}
                </span>
                <span className="wb-cap__detail">
                  {granted === null || granted.apps.length === 0
                    ? 'permissions.device.apps 为空：设备能力只对列表里的进程生效'
                    : granted.apps.join('、')}
                </span>
              </div>
            </div>
          </section>
          <section className="wb-card" aria-label="装配">
            <div className="wb-cap-card-head">
              <div>
                <div className="wb-card__title">装配（运行时）</div>
                <p className="wb-note">
                  这里不显示“已就绪”：宿主是否接上模型、设备驱动是否安装、设备会话是否批准，
                  都要到运行时才有答案。上面两层只说明清单写了什么。
                </p>
              </div>
              <span className="wb-tag">未知</span>
            </div>
          </section>
          <details className="wb-cap-footnotes">
            <summary>错误码与清单加载规则</summary>
            <p className="wb-note">
              每条能力的错误码写在 hbot.d.ts 里（例如 HBOT_STATE_NOT_DECLARED / HBOT_AI_UNAVAILABLE /
              HBOT_DEVICE_NOT_DECLARED / HBOT_TIMER_NO_TARGET）。
              清单写错时核心是整体拒绝加载（HBOT_MANIFEST_INVALID），不会降级成“少一项能力”。
            </p>
          </details>
        </>
      )}
    </div>
  )
}
