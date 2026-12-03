/**
 * 启动台二级页面的公共入口。
 *
 * 这里只保留路由与类型；日志/平台等具体页面在 `hub-page-view.tsx` 里按需 lazy，
 * 避免任何 import 本文件的代码把全部二级页重新拖回首屏。
 */

export { EmptyProject } from './empty-project'
export type { HubPage } from './hub-page-view'
export { HubPageView } from './hub-page-view'
