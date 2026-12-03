/**
 * 新建项目时可选的模板 id 与展示名。
 *
 * 真源是 Rust 的 `hbot_code::manifest::TEMPLATE_IDS`（未知 id 由核心回 `-32002`）；
 * 这份表只负责 UI 选项文案，新增模板时两边同批改。工坊模板库的详情卡仍在
 * `features/studio/studio-catalog.ts`，这里不重复描述能力。
 */

export interface ProjectTemplateOption {
  id: string
  name: string
}

export const PROJECT_TEMPLATES: ProjectTemplateOption[] = [
  { id: 'chat', name: '对话 / 客服' },
  { id: 'agent', name: '任务型 Agent（原型）' },
  { id: 'workflow', name: '流程 / 办理' },
  { id: 'game', name: '游戏 / 互动（文本）' },
  { id: 'voice', name: '语音 / 电话（文本骨架）' },
  { id: 'multi-agent', name: '多智能体（原型）' },
  { id: 'community', name: '社群 / 常驻' },
  { id: 'embedded', name: '嵌入 / 多租户（原型）' },
  { id: 'realtime', name: '实时环境（原型）' },
  { id: 'stream', name: '流式 / 高频（原型）' },
  { id: 'node', name: '跨语言 / 协议' },
]
