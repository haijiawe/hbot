/**
 * 工坊静态目录：模板库与角色库。
 *
 * 这两个库是产品目录，不是运行时数据：`hbot.json` 里没有“模板/角色”字段。
 * 真正的写入走核心命令：模板建项是 `project_create.template`（`scaffold_template`），
 * 角色写回是 `bot_persona_set`；目录卡本身不伪造“已生成”项目或人设写回。
 */

export interface StudioTemplateCard {
  id: string
  code: string
  name: string
  desc: string
  bestFor: string
  tags: string[]
  color: string
}

export interface StudioRoleCard {
  id: string
  name: string
  title: string
  category: string
  color: string
  summary: string
  boundaries: string[]
  channels: string[]
  tags: string[]
}

export const STUDIO_TEMPLATES: StudioTemplateCard[] = [
  {
    id: 'chat',
    code: 'CH',
    name: '对话 / 客服',
    desc: '本地 FAQ 优先，模型兜底；高风险词转人工。',
    bestFor: 'FAQ、售后、售前咨询、陪聊',
    tags: ['本地 FAQ', '转人工', '多轮记忆'],
    color: '#12b7f5',
  },
  {
    id: 'agent',
    code: 'AG',
    name: '任务型 Agent（原型）',
    desc: '单次模型调用做任务拆解；工具循环、MCP、预算尚未接入。',
    bestFor: '任务拆解、提示词验证、原型',
    tags: ['单次模型', '任务拆解', '原型'],
    color: '#7c5cff',
  },
  {
    id: 'workflow',
    code: 'WF',
    name: '流程 / 办理',
    desc: '表单、分支、人工节点，办理结果可审计可回滚。',
    bestFor: '退款、报销、预约、资格审核',
    tags: ['槽位', '分支', '人工审批'],
    color: '#2563eb',
  },
  {
    id: 'game',
    code: 'GM',
    name: '游戏 / 互动（文本）',
    desc: '文本猜数字与战绩；实时对战、设备试玩另走原生 runtime。',
    bestFor: '文本玩法、规则验证、群内小游戏',
    tags: ['文本回合', '猜数字', '非实时'],
    color: '#db2777',
  },
  {
    id: 'voice',
    code: 'VO',
    name: '语音 / 电话（文本骨架）',
    desc: '文本回合骨架；ASR/TTS、低延迟与打断尚未接入。',
    bestFor: '语音链路验证、话术原型',
    tags: ['文本骨架', '待接 ASR/TTS', '非实时'],
    color: '#0f766e',
  },
  {
    id: 'multi-agent',
    code: 'MA',
    name: '多智能体（原型）',
    desc: '单 Bot 关键词路由；子智能体接管与编排尚未接入。',
    bestFor: '路由规则验证、单 Bot 原型',
    tags: ['关键词路由', '单 Bot', '原型'],
    color: '#8b5cf6',
  },
  {
    id: 'community',
    code: 'CM',
    name: '社群 / 常驻',
    desc: '先判断该不该说话，再走风控、限速与沉默策略。',
    bestFor: '群管理、秩序维护、活动运营',
    tags: ['风控词表', '限速', '沉默策略'],
    color: '#f59e0b',
  },
  {
    id: 'embedded',
    code: 'EM',
    name: '嵌入 / 多租户（原型）',
    desc: '按会话前缀演示租户隔离；配额、计费与品牌隔离待宿主侧实现。',
    bestFor: 'SaaS 内嵌助手原型、租户路由验证',
    tags: ['租户前缀', '配额待接', '原型'],
    color: '#0ea5a4',
  },
  {
    id: 'realtime',
    code: 'RT',
    name: '实时环境（原型）',
    desc: '消息驱动原型；没有传感器/设备实时流，设备能力需逐项授权。',
    bestFor: '消息驱动自动化原型、授权流程验证',
    tags: ['消息驱动', '非实时', '授权环境'],
    color: '#ef4444',
  },
  {
    id: 'stream',
    code: 'ST',
    name: '流式 / 高频（原型）',
    desc: '按会话计数，每 10 条聚合一次；采样与热点调模型尚未接入。',
    bestFor: '消息聚合原型、低成本群聊',
    tags: ['计数聚合', '非流式', '低成本'],
    color: '#8b5cf6',
  },
  {
    id: 'node',
    code: 'JS',
    name: '跨语言 / 协议',
    desc: '验证跨语言协议边界；项目仍是 TS + QuickJS，不生成 Node 运行时。',
    bestFor: '协议验证、外部 Node 服务对接',
    tags: ['TS + QuickJS', '无 Node 依赖', '协议验证'],
    color: '#22c55e',
  },
]

export const STUDIO_ROLES: StudioRoleCard[] = [
  {
    id: 'role-after-sales',
    name: '小退',
    title: '售后客服',
    category: '客服',
    color: '#356B5A',
    summary: '处理退款、发票、账号和订单问题；资料不全先补齐，答不上来转人工，不承诺时效。',
    boundaries: ['不承诺退款到账时间', '不代替人工审核', '不编造政策与价格', '不在对话里索要密码或验证码'],
    channels: ['Telegram', '飞书'],
    tags: ['售后', '客服', '退款'],
  },
  {
    id: 'role-community-admin',
    name: '阿巡',
    title: '社群管理员',
    category: '社群',
    color: '#4B5C8C',
    summary: '迎新、规则解释、重复消息治理和禁言；先提示再处理，争议交群主或人工。',
    boundaries: ['不公开羞辱成员', '不越权踢人', '不处理群主未授权的诉求', '不保存私聊内容'],
    channels: ['QQ', '飞书'],
    tags: ['社群', '群管', '秩序'],
  },
  {
    id: 'role-game-guide',
    name: '雾岛',
    title: '游戏新手向导',
    category: '游戏',
    color: '#7B4B78',
    summary: '带新玩家过前 30 分钟；讲操作、任务和服务器规则，不代替玩家做选择。',
    boundaries: ['不承诺掉落和活动结果', '不代替玩家决策', '不泄露后台指令', '不引导线下交易'],
    channels: ['Minecraft', 'QQ'],
    tags: ['游戏', '新手', '引导'],
  },
  {
    id: 'role-internal-helpdesk',
    name: '小助',
    title: '内部 IT 助手',
    category: '内部',
    color: '#4E6246',
    summary: '处理账号、权限、VPN 和打印问题；先给自助步骤，再按影响范围转 IT 工单。',
    boundaries: ['不直接改权限', '不索取员工密码', '不绕过审批', '不承诺恢复时间'],
    channels: ['飞书', 'Slack'],
    tags: ['内部', 'IT', 'Helpdesk'],
  },
  {
    id: 'role-live-control',
    name: '小灯',
    title: '直播场控',
    category: '直播',
    color: '#A55A38',
    summary: '接弹幕、提示优惠和规则、处理刷屏；涉及价格与售后统一转人工。',
    boundaries: ['不改价格', '不承诺库存', '不代替主播口播', '不公开用户信息'],
    channels: ['抖音'],
    tags: ['直播', '场控', '弹幕'],
  },
  {
    id: 'role-sales-advisor',
    name: '小单',
    title: '售前顾问',
    category: '客服',
    color: '#2F6782',
    summary: '按场景推荐方案，先问清预算和约束；报价只引用正式价格表，不私下承诺折扣。',
    boundaries: ['不私下承诺折扣', '不贬低竞品', '不伪造客户案例', '不代替合同审批'],
    channels: ['微信', '企业微信'],
    tags: ['售前', '顾问', '方案'],
  },
]
