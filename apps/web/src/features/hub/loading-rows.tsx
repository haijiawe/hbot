/**
 * 列表首载骨架（B-03）。
 *
 * 为什么只做「首载」：启动台的数据来自本地缓存 + 一次 IPC，正常 1 帧内就到；
 * 骨架的价值是在慢盘 / 大项目 / 首次启动时**区分「还没读到」与「真的没有」**，
 * 不是给每次刷新加动画。所以它挂在 `runStore.hydrated === false` 上，读完即消失。
 */

export function LoadingRows({ rows = 3, label = '正在载入' }: { rows?: number; label?: string }) {
  return (
    <div className="bd-skeleton" role="status" aria-live="polite" aria-label={label}>
      {Array.from({ length: rows }, (_, index) => (
        <span className="bd-skeleton__row" key={index} />
      ))}
    </div>
  )
}
