/**
 * 概览面：单 bot 的 manifest 六项 + 预算 + 三端点 + 最近事件 + 进行中会话 + 待批准。
 *
 * 交接自 D:\Downloads\Mino-Bot\assets\bot-overview.js（B6-B7 的成果）。
 * 按本仓规矩改写：只读 workspace-store / run-store，不发新命令；
 * `projectRoot === null` 时不发任何命令（核心回 -32002）。
 */

import { useEffect } from 'react'
import { useWorkspaceStore } from '../../stores/workspace-store'
import { useRunStore } from '../../stores/run-store'

function Kv({ k, children }: { k: string; children: React.ReactNode }) {
  return (
    <div className='wb-kv'>
      <span className='wb-kv__key'>{k}</span>
      <span className='wb-kv__value'>{children}</span>
    </div>
  )
}

export function OverviewView() {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const manifest = useWorkspaceStore((state) => state.manifest)
  const manifestError = useWorkspaceStore((state) => state.manifestError)
  const refreshManifest = useWorkspaceStore((state) => state.refreshManifest)
  const openFile = useWorkspaceStore((state) => state.openFile)
  const bots = useRunStore((state) => state.bots)
  const logs = useRunStore((state) => state.logs)

  useEffect(() => {
    if (projectRoot === null) return
    void refreshManifest()
  }, [projectRoot, refreshManifest])

  if (projectRoot === null) {
    return <div className='wb-page'><p className='wb-note'>还没有打开项目，概览不可用。</p></div>
  }
  if (manifest === null) {
    return (
      <div className='wb-page'>
        <p className='wb-note' role='alert'>
          {manifestError !== null ? '读不出 manifest：' + manifestError : '正在读取 manifest…'}
        </p>
      </div>
    )
  }

  const running = bots.filter((b) => b.status === 'running').length
  const recent = logs.slice(-5).reverse()
  const pending = manifest.capabilities.filter((c) => c.detail.includes('审批') || c.detail.includes('批准'))
  const limits = manifest.limits

  return (
    <div className='wb-page'>
      <header className='wb-page__hd'>
        <span className='wb-eyebrow'>运行与观测 / 概览</span>
        <h1 className='wb-title'>{manifest.name || '概览'}</h1>
        <p className='wb-sub'>{running} 个实例在跑 · {bots.length} 个注册 · manifest v1</p>
      </header>

      <div className='wb-split'>
        <section className='wb-card'>
          <div className='wb-card__hd'>
            <span className='wb-card__title'>manifest</span>
            <span className='wb-card__note'>六项必填</span>
          </div>
          <Kv k='name'>{manifest.name || '—'}</Kv>
          <Kv k='entry'><code>{manifest.entry}</code></Kv>
          <Kv k='platform'>{manifest.platform || '—'}</Kv>
          <Kv k='http 源'>{manifest.httpHosts.length ? manifest.httpHosts.join(' / ') : '无'}</Kv>
          <Kv k='设备授权'>{manifest.device ? manifest.device.sub.join(' / ') : '未声明'}</Kv>
          <Kv k='能力声明'>{manifest.declaredCount} / {manifest.capabilities.length} 已声明</Kv>
        </section>

        <section className='wb-card'>
          <div className='wb-card__hd'>
            <span className='wb-card__title'>预算</span>
            <span className='wb-card__note'>任一触发即停</span>
          </div>
          <Kv k='handlerMs'>{limits.handlerMs ?? '—'}</Kv>
          <Kv k='heapMb'>{limits.heapMb ?? '—'}</Kv>
          <Kv k='maxPendingJobs'>{limits.maxPendingJobs ?? '—'}</Kv>
          <Kv k='quotaMb'>{limits.quotaMb ?? '—'}</Kv>
        </section>

        <section className='wb-card'>
          <div className='wb-card__hd'>
            <span className='wb-card__title'>最近事件</span>
            <span className='wb-card__note'>日志尾 5 行</span>
          </div>
          {recent.length ? (
            <ul className='wb-list'>
              {recent.map((line, i) => (
                <li className='wb-list__row' key={i}>
                  <span className='wb-pill'>{line.level}</span> {line.message}
                </li>
              ))}
            </ul>
          ) : <p className='wb-note'>还没有事件</p>}
        </section>

        <section className='wb-card'>
          <div className='wb-card__hd'>
            <span className='wb-card__title'>待批准</span>
            <span className='wb-pill wb-pill--warn'>{pending.length}</span>
          </div>
          {pending.length ? (
            <ul className='wb-list'>
              {pending.map((c) => <li className='wb-list__row' key={c.id}>{c.label} · 还没人批</li>)}
            </ul>
          ) : <p className='wb-note'>没有需要审批的动作</p>}
        </section>
      </div>

      <div className='wb-topbar'>
        <button className='wb-btn' type='button' onClick={() => openFile('hbot.json')}>manifest 原文</button>
      </div>
    </div>
  )
}
