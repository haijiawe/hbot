/**
 * 外壳 URL 状态：`?view=hub&hub=logs` / `?view=project&surface=settings`。
 *
 * 只负责“状态 ↔ 查询串”的纯转换，不碰 React、不读 `window` 之外的东西；
 * 外壳用 `pushState` 写入、用 `popstate` 读回，浏览器前进/后退因此能回到同一个页面。
 */

import type { HubPage } from '../features/hub/hub-pages'
import type { ShellView } from './botdeck-sidebar'
import type { StudioPage, StudioSurface } from '../features/studio/studio-pages'

export interface ShellUrlState {
  view: ShellView
  hubPage: HubPage
  studioPage: StudioPage
  studioSurface: StudioSurface
}

const HUB_PAGES: readonly HubPage[] = [
  'overview',
  'inspection',
  'logs',
  'platforms',
  'capabilities',
  'roles',
  'settings',
  'board',
  'docs',
]
const STUDIO_PAGES: readonly StudioPage[] = ['overview', 'templates', 'roles']
const STUDIO_SURFACES: readonly StudioSurface[] = [
  'blueprint',
  'roleplay',
  'workbench',
  'capability',
  'channels',
  'conversations',
  'players',
  'settings',
  'orchestration',
  'evaluation',
  'release',
  'observe',
  'engineering',
]

function pick<T extends string>(value: string | null, allowed: readonly T[], fallback: T): T {
  return allowed.includes(value as T) ? (value as T) : fallback
}

/** 从查询串读出外壳状态；非法值回到默认页，不抛错。 */
export function readShellUrl(search: string): ShellUrlState {
  const params = new URLSearchParams(search)
  const view = pick(params.get('view'), ['hub', 'studio', 'project', 'code'] as const, 'hub')
  return {
    view,
    hubPage: pick(params.get('hub'), HUB_PAGES, 'overview'),
    studioPage: pick(params.get('studio'), STUDIO_PAGES, 'overview'),
    studioSurface: pick(params.get('surface'), STUDIO_SURFACES, 'workbench'),
  }
}

/** 把外壳状态写成站内相对地址（保留 pathname，丢弃无关查询参数）。 */
export function shellUrl(state: ShellUrlState, pathname = window.location.pathname): string {
  const params = new URLSearchParams()
  params.set('view', state.view)
  if (state.view === 'hub') params.set('hub', state.hubPage)
  if (state.view === 'studio' || state.view === 'project') {
    params.set('studio', state.studioPage)
    params.set('surface', state.studioSurface)
  }
  return `${pathname}?${params.toString()}`
}
