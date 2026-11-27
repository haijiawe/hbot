/**
 * 布局唯一真源：`lib/layout.ts` 的窗口宽度钳制（P1-9 最小窗口）。
 *
 * 这里钉的是「960×600 也不能把编辑区挤没」这条判据，不是像素级外观：
 * 断言只用 layout.ts 自己导出的常量算，组件里不出现字面量像素。
 */

import { describe, expect, it } from 'vitest'
import {
  ACTIVITY_BAR_WIDTH,
  AGENT_MIN_WIDTH,
  BOTDECK_HEADER_HEIGHT,
  BOTDECK_STATUS_BAR_HEIGHT,
  DEFAULT_LAYOUT,
  DIVIDER_SIZE,
  EDITOR_MIN_WIDTH,
  freeWidthForPanels,
  resolveBotDeckLayout,
  resolveLayout,
  type LayoutState,
  type ResolvedLayout,
} from './layout'

/** 编辑区实际能拿到的宽度：视口减掉活动栏、分隔线与两块面板。 */
function editorWidth(resolved: ResolvedLayout, viewportWidth: number): number {
  const dividers =
    (resolved.sidebarVisible ? resolved.dividerSize : 0) +
    (resolved.agentVisible ? resolved.dividerSize : 0)
  return viewportWidth - resolved.activityBarWidth - dividers - resolved.sidebarWidth - resolved.agentWidth
}

function state(patch: Partial<LayoutState> = {}): LayoutState {
  return { ...DEFAULT_LAYOUT, ...patch }
}

describe('EDITOR_MIN_WIDTH', () => {
  it('编辑区下限是 320px（P1-9 的验收线）', () => {
    expect(EDITOR_MIN_WIDTH).toBe(320)
  })

  it('freeWidthForPanels 扣掉活动栏、编辑区下限与两条分隔线', () => {
    // 两侧都显示：活动栏 + 编辑区下限 + 两条分隔线。
    expect(freeWidthForPanels(960, true)).toBe(
      960 - ACTIVITY_BAR_WIDTH - EDITOR_MIN_WIDTH - DIVIDER_SIZE - DIVIDER_SIZE,
    )
    // 侧栏折叠时它那条分隔线不画，也就不能占宽度。
    expect(freeWidthForPanels(960, false)).toBe(
      960 - ACTIVITY_BAR_WIDTH - EDITOR_MIN_WIDTH - DIVIDER_SIZE,
    )
  })
})

describe('resolveLayout（不给视口宽度）', () => {
  it('保持旧行为：只按各自的下上限 clamp', () => {
    const resolved = resolveLayout(state({ sidebarWidth: 9999, agentWidth: 9999 }))
    expect(resolved.sidebarWidth).toBeGreaterThan(0)
    expect(resolved.agentWidth).toBeGreaterThan(0)
    expect(resolved.sidebarVisible).toBe(true)
    expect(resolved.agentVisible).toBe(true)
  })

  it('非有限视口宽度（NaN / Infinity）不做钳制，避免算出 NaN 布局', () => {
    for (const viewportWidth of [Number.NaN, Number.POSITIVE_INFINITY]) {
      const resolved = resolveLayout(state(), viewportWidth)
      expect(resolved.agentVisible).toBe(true)
      expect(resolved.agentWidth).toBe(DEFAULT_LAYOUT.agentWidth)
    }
  })
})

describe('resolveLayout（960×600 最小窗口）', () => {
  it('默认宽度下 960 视口仍给编辑区至少 320px', () => {
    const viewportWidth = 960
    const resolved = resolveLayout(state(), viewportWidth)
    expect(editorWidth(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })

  it('默认宽度 + 960 视口时 Agent 栏放不下它的下限：自动折叠', () => {
    const resolved = resolveLayout(state(), 960)
    // 侧栏 280 之后只剩 302px < AGENT_MIN_WIDTH(320)，宁可折叠也不裁到 302。
    expect(resolved.agentVisible).toBe(false)
    expect(resolved.agentWidth).toBe(0)
    expect(resolved.sidebarWidth).toBe(DEFAULT_LAYOUT.sidebarWidth)
  })

  it('侧栏收到最窄（240）时 Agent 栏还能保住，编辑区不被压到 320 以下', () => {
    const viewportWidth = 960
    const resolved = resolveLayout(state({ sidebarWidth: 240 }), viewportWidth)
    expect(resolved.agentVisible).toBe(true)
    expect(resolved.agentWidth).toBeGreaterThanOrEqual(AGENT_MIN_WIDTH)
    expect(editorWidth(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })

  it('侧栏折叠后 Agent 栏拿回被侧栏占的空间', () => {
    const viewportWidth = 960
    const resolved = resolveLayout(state({ sidebarCollapsed: true }), viewportWidth)
    expect(resolved.sidebarWidth).toBe(0)
    expect(resolved.sidebarVisible).toBe(false)
    expect(resolved.agentVisible).toBe(true)
    expect(resolved.agentWidth).toBe(DEFAULT_LAYOUT.agentWidth)
    expect(editorWidth(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })
})

describe('resolveLayout（钳制顺序：先压 Agent，再折叠）', () => {
  it('Agent 宽度被压到剩余空间，但不低于 AGENT_MIN_WIDTH', () => {
    const viewportWidth = 1000
    // 可用给 Agent 的宽度 = 1000-48-320-5-5-240 = 382 → 用户要的 380 能整块放下。
    const roomy = resolveLayout(state({ sidebarWidth: 240, agentWidth: 380 }), viewportWidth)
    expect(roomy.agentWidth).toBe(380)

    // 用户把 Agent 拖到 560：仍放得下吗？382 < 560 → 压到 382（编辑区正好 320）。
    const squeezed = resolveLayout(state({ sidebarWidth: 240, agentWidth: 560 }), viewportWidth)
    expect(squeezed.agentVisible).toBe(true)
    expect(squeezed.agentWidth).toBe(382)
    expect(editorWidth(squeezed, viewportWidth)).toBe(EDITOR_MIN_WIDTH)
  })

  it('压到 AGENT_MIN_WIDTH 仍放不下才折叠（不是先折叠再想办法）', () => {
    // 1000-48-320-5-5-420 = 202 < 320 → 折叠；侧栏保持 420 不动。
    const resolved = resolveLayout(state({ sidebarWidth: 420 }), 1000)
    expect(resolved.sidebarWidth).toBe(420)
    expect(resolved.agentVisible).toBe(false)
    expect(editorWidth(resolved, 1000)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })

  it('宽视口不该被动到：用户的宽度原样保留', () => {
    const viewportWidth = 1600
    const resolved = resolveLayout(state({ sidebarWidth: 300, agentWidth: 500 }), viewportWidth)
    expect(resolved.sidebarWidth).toBe(300)
    expect(resolved.agentWidth).toBe(500)
    expect(editorWidth(resolved, viewportWidth)).toBeGreaterThan(EDITOR_MIN_WIDTH)
  })

  it('常见视口宽度全部满足编辑区 ≥ 320（960 起）', () => {
    for (const viewportWidth of [960, 1024, 1152, 1280, 1440, 1920]) {
      for (const layout of [
        state(),
        state({ sidebarWidth: 420, agentWidth: 560 }),
        state({ sidebarWidth: 240, agentWidth: 560 }),
        state({ sidebarCollapsed: true, agentWidth: 560 }),
      ]) {
        const resolved = resolveLayout(layout, viewportWidth)
        expect(editorWidth(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
      }
    }
  })
})

describe('resolveBotDeckLayout（单壳）', () => {
  function editorWidthOf(resolved: ReturnType<typeof resolveBotDeckLayout>, viewportWidth: number): number {
    const dividers =
      (resolved.sidebarVisible ? resolved.dividerSize : 0) +
      (resolved.agentVisible ? resolved.dividerSize : 0)
    return viewportWidth - dividers - resolved.sidebarWidth - resolved.agentWidth
  }

  it('固定 header / statusbar 高度来自 layout.ts，不在组件里写死', () => {
    const resolved = resolveBotDeckLayout(state(), 1440)
    expect(resolved.headerHeight).toBe(BOTDECK_HEADER_HEIGHT)
    expect(resolved.statusBarHeight).toBe(BOTDECK_STATUS_BAR_HEIGHT)
  })

  it('1440 视口：侧栏与 Agent 同时可见，编辑区不小于 320', () => {
    const viewportWidth = 1440
    const resolved = resolveBotDeckLayout(state(), viewportWidth)
    expect(resolved.sidebarVisible).toBe(true)
    expect(resolved.agentVisible).toBe(true)
    expect(editorWidthOf(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })

  it('窄视口先折叠 Agent，而不是把编辑区压到 320 以下', () => {
    const viewportWidth = 900
    const resolved = resolveBotDeckLayout(state(), viewportWidth)
    expect(resolved.agentVisible).toBe(false)
    expect(resolved.agentWidth).toBe(0)
    expect(editorWidthOf(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })

  it('折叠侧栏后 Agent 拿回空间，且不出现负宽度', () => {
    const viewportWidth = 900
    const resolved = resolveBotDeckLayout(state({ sidebarCollapsed: true }), viewportWidth)
    expect(resolved.sidebarWidth).toBe(0)
    expect(resolved.sidebarVisible).toBe(false)
    expect(resolved.agentVisible).toBe(true)
    expect(editorWidthOf(resolved, viewportWidth)).toBeGreaterThanOrEqual(EDITOR_MIN_WIDTH)
  })

  it('390×844 进入窄屏：Agent 强制折叠，侧栏变抽屉但仍保留宽度', () => {
    const resolved = resolveBotDeckLayout(state(), 390)
    expect(resolved.compact).toBe(true)
    expect(resolved.agentVisible).toBe(false)
    expect(resolved.agentWidth).toBe(0)
    expect(resolved.sidebarVisible).toBe(true)
    // 抽屉是浮层，不占主区网格列；主区拿满 390。
    expect(resolved.sidebarWidth).toBeGreaterThan(0)
    expect(resolved.sidebarWidth).toBeLessThanOrEqual(300)
  })

  it('390 下即使桌面偏好折叠过侧栏，抽屉仍有可读宽度（0 会让抽屉变成一条线）', () => {
    const resolved = resolveBotDeckLayout(state({ sidebarCollapsed: true }), 390)
    expect(resolved.compact).toBe(true)
    expect(resolved.sidebarVisible).toBe(false)
    expect(resolved.sidebarWidth).toBeGreaterThan(0)
  })

  it('760 是窄屏断点：下方抽屉，760 及以上保持常规列', () => {
    expect(resolveBotDeckLayout(state(), 759).compact).toBe(true)
    expect(resolveBotDeckLayout(state(), 760).compact).toBe(false)
  })
})
