/**
 * 没有打开项目时的统一空态。
 *
 * 启动页、开发页和旧启动台都要用同一份：入口只有“打开项目”，最近项目只是
 * 本地打开记录的快捷方式，不是全局 Bot 目录。
 */

import '../../styles/hub-pages.css'
import { BotDeckIcon } from '../../app/botdeck-icons'
import { formatTime, projectPath } from '../../lib/project-facts'
import { openProject } from '../../lib/project-actions'
import { readRecentProjects } from '../../lib/recent-projects'
import { useWorkspaceStore } from '../../stores/workspace-store'

export function EmptyProject() {
  const showProjectDialog = useWorkspaceStore((state) => state.showProjectDialog)
  const recent = readRecentProjects()
  return (
    <div className="bd-empty" role="status" aria-label="还没有打开项目">
      <div className="bd-empty__icon">
        <BotDeckIcon name="project" size={28} />
      </div>
      <h2>还没有打开项目</h2>
      <p>
        按 <kbd>Shift</kbd> + <kbd>Ctrl</kbd> + <kbd>O</kbd> 打开项目，或从左侧栏点击「打开项目…」。
        一个文件夹就是一个 Bot 项目；启动和开发都围绕它。
      </p>
      {recent.length > 0 ? (
        <section className="bd-recent" aria-label="最近打开的项目">
          <h3 className="bd-recent__title">最近打开</h3>
          <ul className="bd-recent__list">
            {recent.slice(0, 3).map((item) => (
              <li key={item.path}>
                <button
                  type="button"
                  className="bd-recent__item"
                  onClick={() => {
                    // 打开失败会由 project-actions 写进状态栏；这里不再弹第二个错误层。
                    void openProject(item.path).catch(() => undefined)
                  }}
                >
                  <span className="bd-recent__name">{item.name}</span>
                  <span className="bd-recent__path">{projectPath(item.path)}</span>
                  <span className="bd-recent__time">{formatTime(item.at)}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
      <button
        type="button"
        className="bd-btn bd-btn--primary"
        onClick={() => showProjectDialog('open')}
      >
        打开项目…
      </button>
    </div>
  )
}
