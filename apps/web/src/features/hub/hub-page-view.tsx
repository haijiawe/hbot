/**
 * 启动台的二级页面路由。
 *
 * 页面壳按路由拆开：日志与平台接入各自 lazy，能力/设置/作业/文档只保留薄壳，
 * 避免启动台首屏把每个二级页的实现都打进同一个 chunk。
 */

import { Suspense, lazy } from 'react'
import '../../styles/hub-pages.css'
import { BotRunHome } from '../bot/bot-run-home'
import { HubBoardPage, HubCapabilitiesPage, HubDocsPage, HubSettingsPage } from './hub-embedded-pages'
import { LoadingRows } from './loading-rows'

const HubLogs = lazy(() => import('./hub-logs-page').then((m) => ({ default: m.HubLogs })))
const HubPlatforms = lazy(() => import('./hub-platforms-page').then((m) => ({ default: m.HubPlatforms })))
const HubInspection = lazy(() => import('./hub-inspection').then((m) => ({ default: m.HubInspection })))
const StudioRoleLibrary = lazy(() => import('../studio/studio-pages').then((m) => ({ default: m.StudioRoleLibrary })))

export type HubPage =
  'overview' | 'inspection' | 'logs' | 'platforms' | 'capabilities' | 'roles' | 'settings' | 'board' | 'docs'

interface HubPageProps {
  page: HubPage
  onNavigate: (page: HubPage) => void
  onOpenDev?: () => void
  onOpenBot?: () => void
  onOpenSettings?: () => void
  onOpenChannels?: () => void
}

export function HubPageView({ page, onNavigate, onOpenDev, onOpenBot, onOpenSettings, onOpenChannels }: HubPageProps) {
  switch (page) {
    case 'overview':
      return (
        <BotRunHome
          onOpenDev={onOpenDev ?? (() => undefined)}
          onOpenSettings={onOpenSettings ?? (() => undefined)}
          onOpenChannels={onOpenChannels ?? (() => undefined)}
          onNavigate={onNavigate}
        />
      )
    case 'logs':
      return (
        <Suspense fallback={<LoadingRows rows={4} label="正在载入运行日志" />}>
          <HubLogs />
        </Suspense>
      )
    case 'platforms':
      return (
        <Suspense fallback={<LoadingRows rows={4} label="正在载入平台状态" />}>
          <HubPlatforms onOpenChannels={onOpenChannels} onOpenDev={onOpenDev} />
        </Suspense>
      )
    case 'capabilities':
      return <HubCapabilitiesPage onOpenBot={onOpenBot} onOpenDev={onOpenDev} />
    case 'settings':
      return <HubSettingsPage />
    case 'board':
      return <HubBoardPage />
    case 'docs':
      return <HubDocsPage />
    case 'inspection':
      return (
        <Suspense fallback={<LoadingRows rows={4} label="正在载入巡检快照" />}>
          <HubInspection onNavigate={onNavigate} />
        </Suspense>
      )
    case 'roles':
      return (
        <Suspense fallback={<LoadingRows rows={4} label="正在载入角色库" />}>
          <StudioRoleLibrary surface="hub" onBack={() => onNavigate('overview')} />
        </Suspense>
      )
    default:
      return null
  }
}
