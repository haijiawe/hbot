import { describe, expect, it } from 'vitest'
import { readShellUrl, shellUrl } from './shell-url'

describe('外壳 URL 状态', () => {
  it('读取合法 view/hub/studio/surface', () => {
    expect(readShellUrl('?view=hub&hub=logs')).toMatchObject({ view: 'hub', hubPage: 'logs' })
    expect(readShellUrl('?view=project&studio=templates&surface=settings')).toMatchObject({
      view: 'project',
      studioPage: 'templates',
      studioSurface: 'settings',
    })
  })

  it('非法值回到默认页，不抛错', () => {
    expect(readShellUrl('?view=nope&hub=nope&studio=nope&surface=nope')).toEqual({
      view: 'hub',
      hubPage: 'overview',
      studioPage: 'overview',
      studioSurface: 'workbench',
    })
  })

  it('按视图写出必要的参数，并丢掉无关参数', () => {
    expect(
      shellUrl(
        { view: 'hub', hubPage: 'board', studioPage: 'roles', studioSurface: 'settings' },
        '/app',
      ),
    ).toBe('/app?view=hub&hub=board')
    expect(
      shellUrl(
        { view: 'project', hubPage: 'logs', studioPage: 'roles', studioSurface: 'settings' },
        '/app',
      ),
    ).toBe('/app?view=project&studio=roles&surface=settings')
    expect(
      shellUrl(
        { view: 'code', hubPage: 'logs', studioPage: 'roles', studioSurface: 'settings' },
        '/app',
      ),
    ).toBe('/app?view=code')
  })
})
