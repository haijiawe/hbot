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

import { useEffect } from 'react'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { MATRIX_ROWS, TEMPLATE_LABELS, cellTone } from '../../lib/scaffold-matrix'

/** 设备子能力的展示名（核心的 5 个 snake_case 值，`crates/hbot-core/src/device.rs:35-48`）。 */
const DEVICE_LABELS: Record<string, string> = {
  screen: '截图',
  ocr: '读屏文字',
  input: '键鼠注入',
  window: '窗口操作',
  clipboard: '剪贴板',
}

export function CapabilitiesView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const manifest = useWorkspaceStore((state) => state.manifest)
  const manifestError = useWorkspaceStore((state) => state.manifestError)
  const refreshManifest = useWorkspaceStore((state) => state.refreshManifest)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)

  useEffect(() => {
    if (projectRoot === null) return
    void refreshManifest()
  }, [projectRoot, refreshManifest])

  const declared = manifest === null ? [] : manifest.capabilities.filter((row) => row.declared)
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
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">MANIFEST</div>
        <h2 className="wb-title">能力</h2>
        <span className="wb-pill">{pill}</span>
        <div className="wb-actions">
          <button className="wb-btn" type="button" onClick={() => void refreshManifest()} disabled={projectRoot === null}>
            重读清单
          </button>
        </div>
      </header>
      {projectRoot === null ? (
        <>
          <p className="wb-empty">先打开一个项目。</p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => showProjectDialog('open')}>
              打开项目…
            </button>
          </div>
        </>
      ) : manifest === null && manifestError !== null ? (
        // 核心对坏清单是整体拒绝加载（deny_unknown_fields / 超限），这里必须报原因而不是显示"未声明"。
        <>
          <p className="wb-error" role="alert">
            {manifestError}
          </p>
          <div className="wb-actions">
            <button className="wb-btn" type="button" onClick={() => void refreshManifest()}>
              重试
            </button>
          </div>
        </>
      ) : manifest === null ? (
        <p className="wb-empty" role="status">
          正在读 hbot.json…
        </p>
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
                hbot.json 里一条能力都没声明：ctx.state.kv / ctx.ai / ctx.sql / ctx.jobs / ctx.timer /
                ctx.session 调了都会命中 HBOT_*_NOT_DECLARED。下面逐行给出字段名（设备能力在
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
            {manifest.capabilities.map((row) => (
              <div key={row.id} className={row.declared ? 'wb-cap wb-cap--on' : 'wb-cap'}>
                <span className="wb-cap__name">{row.label}</span>
                <span className={row.declared ? 'wb-tag wb-tag--on' : 'wb-tag'}>
                  {row.declared ? '声明' : '未声明'}
                </span>
                <span className="wb-cap__detail">
                  {row.declared
                    ? row.source.length > 0
                      ? row.source + '：' + row.detail
                      : row.detail
                    : 'hbot.json 里没有 ' + (row.source.length > 0 ? row.source : row.id)}
                </span>
              </div>
            ))}
          </section>
          <section className="wb-card" aria-label="授权">
            <div className="wb-card__title">授权（permissions）</div>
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
          </section>
          <section className="wb-card" aria-label="装配">
            <div className="wb-card__title">装配（运行时）</div>
            <p className="wb-note">
              这一层界面看不到：宿主有没有接上模型、设备驱动装没装、你有没有在弹窗里批过，都要到运行时才有答案。
              上面两层的"已声明/已授权"只说明清单写了什么 —— 声明不等于可用。
            </p>
          </section>
          <p className="wb-note">
            每条能力的错误码写在 hbot.d.ts 里（例如
            HBOT_STATE_NOT_DECLARED / HBOT_AI_UNAVAILABLE / HBOT_DEVICE_NOT_DECLARED / HBOT_TIMER_NO_TARGET）。
            清单写错时核心是整体拒绝加载（HBOT_MANIFEST_INVALID），不会降级成"少一项能力"。
          </p>
        </>
      )}
      {/* 12×7 实现矩阵是 kit 的静态契约，不依赖 manifest 是否读得出 */}
      <section className="wb-card" aria-label="模板实现矩阵">
        <div className="wb-card__hd">
          <span className="wb-card__title">12 模块 × 7 模板</span>
          <span className="wb-card__note">声明 ≠ 装配 ≠ 授权</span>
        </div>
        <div className="cap-matrix">
          <div className="cap-matrix__row cap-matrix__row--hd">
            <span className="cap-matrix__module">通用模块</span>
            {TEMPLATE_LABELS.map((t) => <span className="cap-matrix__cell" key={t}>{t}</span>)}
          </div>
          {MATRIX_ROWS.map(([label, cells]) => (
            <div className="cap-matrix__row" key={label}>
              <span className="cap-matrix__module">{label}</span>
              {cells.map((text, i) => (
                <span
                  className={`cap-matrix__cell cap-matrix__cell--${cellTone(text)}`}
                  key={i}
                  title={`${label} @ ${TEMPLATE_LABELS[i]}：${text}`}
                >{text}</span>
              ))}
            </div>
          ))}
        </div>
        <p className="wb-note">
          逐字来自 bot-starter-kit 的 docs/scaffold-matrix.md：「留接口」指字段与函数位置已留好，接真实现只改一处。
          颜色只是档位提示，真正的形态写在格子里（留了 TODO / 用便宜档 / 预算即风控）。
        </p>
      </section>
    </div>
  )
}

/** 侧栏摘要：声明概要 + 跳到主区看 12×7 矩阵。 */
export function CapabilitiesSide() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const manifest = useWorkspaceStore((state) => state.manifest)
  const setSidebarView = useWorkspaceStore((state) => state.setSidebarView)
  const declared = manifest === null ? 0 : manifest.declaredCount
  const total = manifest === null ? 0 : manifest.capabilities.length

  return (
    <div className="wb-page">
      <header className="wb-head">
        <div className="wb-eyebrow">MANIFEST</div>
        <h2 className="wb-title">能力</h2>
        <span className="wb-pill">{projectRoot === null ? '未打开项目' : declared + ' / ' + total + ' 已声明'}</span>
      </header>
      <p className="wb-note">
        这里只放声明概要。12 模块 × 7 模板的实现深度矩阵在右侧主区域 —— 侧栏太窄，7 列会折成竖线。
      </p>
      {manifest !== null ? (
        <ul className="wb-list">
          {manifest.capabilities.map((row) => (
            <li className="wb-list__row" key={row.id}>
              <span className={row.declared ? 'wb-tag wb-tag--on' : 'wb-tag'}>{row.declared ? '声明' : '未声明'}</span>
              {' '}{row.label}
            </li>
          ))}
        </ul>
      ) : <p className="wb-empty">manifest 读不出或正在读取。</p>}
      <div className="wb-actions">
        <button className="wb-btn" type="button" onClick={() => setSidebarView('capabilities')}>
          在主区查看矩阵
        </button>
      </div>
    </div>
  )
}
