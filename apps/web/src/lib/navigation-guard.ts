/**
 * 页面内的“未保存修改”离开守卫。
 *
 * 只给单壳这种没有路由库的页面用：表单组件注册一个同步确认函数，外壳在所有
 * 主动导航入口调用 `confirmLeaveGuard()`；浏览器刷新/关闭由 `beforeunload` 兜底。
 * 返回 false 表示用户取消，调用方必须停止导航。
 */

type Guard = () => boolean

let activeGuard: Guard | null = null

/** 注册守卫；返回注销函数（只注销自己，避免覆盖后来注册的页面）。 */
export function registerNavigationGuard(guard: Guard): () => void {
  activeGuard = guard
  return () => {
    if (activeGuard === guard) activeGuard = null
  }
}

/** 当前页面是否允许离开；没有注册守卫时永远允许。 */
export function confirmLeaveGuard(): boolean {
  return activeGuard === null ? true : activeGuard()
}
