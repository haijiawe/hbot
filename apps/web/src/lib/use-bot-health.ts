/**
 * 「这个 bot 能不能跑」的唯一数据入口（首页与 Agent 栏共用）。
 *
 * 三份输入缺一不可：清单（`workspaceStore.manifest`）、入口源码（`fs.read`）、bot 列表
 * （`runStore.bots`）。判据本身在 `lib/bot-health.ts`（纯函数），这里只负责取数与订阅。
 *
 * 为什么做成 hook 而不是各页面自己取：Agent 的建议项要把"未通过项"编进 prompt，
 * 如果它自己再取一遍、口径就会漂移 —— 首页说"6/6 就绪"而 Agent 说"入口读不到"，
 * 这种自相矛盾比不给建议更糟。取数与判据各只有一处，是本文件存在的理由。
 *
 * 入口读不到**不是错误**：清单可以先写、文件后建。所以 `entrySource` 为 null 只让判据给
 * `warn`，不抛、不写 `error`（那会把新建项目的首页一进去就染红）。
 */

import { useEffect, useMemo, useState } from 'react'
import { botHealth, healthCounts, worstState, type HealthItem, type HealthState } from './bot-health'
import type { ManifestView } from './bot-manifest'
import { dispatch } from './ipc'
import { useRunStore } from '../stores/run-store'
import { useWorkspaceStore } from '../stores/workspace-store'

export interface BotHealthState {
  health: HealthItem[]
  counts: { ok: number; warn: number; todo: number; total: number }
  worst: HealthState
  manifest: ManifestView | null
  manifestError: string | null
  /** 入口相对路径；空串 = 清单没声明。 */
  entryPath: string
  /** 入口源码；null = 还没读到。 */
  entrySource: string | null
}

export function useBotHealth(): BotHealthState {
  const projectRoot = useWorkspaceStore((state) => state.projectRoot)
  const manifest = useWorkspaceStore((state) => state.manifest)
  const manifestError = useWorkspaceStore((state) => state.manifestError)
  const botsFile = useWorkspaceStore((state) => state.botsFile)
  const refreshBotsFile = useWorkspaceStore((state) => state.refreshBotsFile)
  const refreshManifest = useWorkspaceStore((state) => state.refreshManifest)
  const bots = useRunStore((state) => state.bots)
  const [entrySource, setEntrySource] = useState<string | null>(null)

  useEffect(() => {
    if (projectRoot === null) return
    void refreshManifest()
    void refreshBotsFile()
  }, [projectRoot, refreshManifest, refreshBotsFile])

  const entryPath = manifest !== null ? manifest.entry : ''

  useEffect(() => {
    if (projectRoot === null || entryPath.length === 0) {
      setEntrySource(null)
      return
    }
    let alive = true
    void (async () => {
      try {
        const file = await dispatch({ type: 'fs.read', path: entryPath })
        if (alive) setEntrySource(file.content)
      } catch {
        if (alive) setEntrySource(null)
      }
    })()
    return () => {
      alive = false
    }
  }, [projectRoot, entryPath])

  const health = useMemo(
    () => botHealth({ manifest, manifestError, bots, entrySource, channelsRaw: botsFile }),
    [manifest, manifestError, bots, entrySource, botsFile],
  )

  return {
    health,
    counts: healthCounts(health),
    worst: worstState(health),
    manifest,
    manifestError,
    entryPath,
    entrySource,
  }
}
