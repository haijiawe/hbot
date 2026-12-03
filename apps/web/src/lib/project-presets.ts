/**
 * 新建项目时可选的 Bot 类型 preset。
 *
 * 真源是 Rust 的 `hbot_code::manifest::PRESET_IDS` / `templates/presets/*.json`；
 * 这份表只负责 UI 选项文案。preset 与「起始模板」互斥：preset 自带基础模板
 * 和功能包 bundle，选了它就不再单独选模板。
 *
 * 文案必须与 `crates/hbot-code/templates/presets/*.json` 逐字一致，
 * `project-presets.test.ts` 会读真源逐项比对；新增 preset 时两处一起改。
 */

export interface ProjectPresetOption {
  id: string
  name: string
  summary: string
}

export const PROJECT_PRESETS: ProjectPresetOption[] = [
  {
    id: 'community-admin',
    name: '社群管理 Bot',
    summary: '欢迎、规则、关键词、反刷屏、活跃统计、管理日志、投票与事件提醒；不含踢人/禁言',
  },
  {
    id: 'community-fun',
    name: '社群互动 Bot',
    summary: '40+ 互动包：投票、抽签、骰子、抽卡、猜词、语录、漂流瓶、睡眠、菜谱、小说与聊天统计',
  },
  {
    id: 'community-moderator',
    name: '社群治理 Bot（可执行群管）',
    summary: '欢迎、规则、关键词、反刷屏、警告、禁言、解禁、踢人、撤回、投票与事件提醒',
  },
  {
    id: 'support-kb',
    name: '客服与知识库 Bot',
    summary: 'FAQ、自定义知识库、工单、转人工、工作时间、联系方式、工单列表与认领关闭',
  },
  {
    id: 'utility-query',
    name: '工具查询 Bot',
    summary: '天气、翻译、RSS、GitHub、B 站、Steam、影视、点歌、游戏查询、图片/语音工具与开发小工具',
  },
  {
    id: 'game-economy',
    name: '游戏经济 Bot',
    summary: '签到、积分、钱包、排行榜、钓鱼、抽卡、骰子、猜词、扑克、塔罗、商店、每日任务、抽签与运势',
  },
  {
    id: 'game-community',
    name: '游戏社区 Bot',
    summary: '组队、队伍列表、Steam/Warframe/Minecraft/游戏王查询、炉石、原神资料、扑克与骰子',
  },
  {
    id: 'feed-push',
    name: '订阅推送 Bot',
    summary: 'RSS、B 站动态、B 站视频解析/封面、GitHub、天气、QQ 空间源与订阅清单',
  },
  {
    id: 'ai-companion',
    name: 'AI 陪伴 Bot',
    summary: '人设、心情、好感度、日常、长期记忆、回忆与可选的全消息回复',
  },
  {
    id: 'workflow-approval',
    name: '企业审批 Bot',
    summary: '发起审批、待办列表、通过/驳回、我的审批与事件提醒；不接飞书/企微审批 API',
  },
  {
    id: 'commerce-sales',
    name: '电商与销售 Bot',
    summary: '商品目录、库存、下单、订单、发货、售前线索与客服 FAQ；不接支付和真实物流',
  },
  {
    id: 'hr-helpdesk',
    name: 'HR 服务台 Bot',
    summary: '员工政策、FAQ、工单、转人工与请假/报销审批；不接 HR 系统',
  },
  {
    id: 'it-helpdesk',
    name: 'IT 服务台 Bot',
    summary: 'IT 报障、知识库、工单、转人工与变更审批；不接监控/资产系统',
  },
  {
    id: 'education-tutor',
    name: '学习辅导 Bot',
    summary: '出题、答题、错题本、学习计划、课程 FAQ 与学习记忆；不接学校系统',
  },
  {
    id: 'booking-desk',
    name: '预约接待 Bot',
    summary: '排班、预约、我的预约、取消与预约列表；不接日历和会议室系统',
  },
  {
    id: 'content-creator',
    name: '内容创作 Bot',
    summary: '选题、写稿、排期、内容日历、发布清单、发布标记与数据复盘；不自动发帖',
  },
  {
    id: 'crm-desk',
    name: 'CRM 与销售 Bot',
    summary: '客户/线索、阶段推进、跟进记录、负责人分配、预计/成交金额与销售漏斗；不接外部 CRM',
  },
  {
    id: 'recruiting-desk',
    name: '招聘与面试 Bot',
    summary: '职位、候选人、面试安排、评分反馈、阶段推进与招聘漏斗；不接招聘网站',
  },
  {
    id: 'live-ops',
    name: '直播运营 Bot',
    summary: '开播流程、讲解清单、弹幕抽奖、场控词、直播数据与复盘；不接直播平台事件',
  },
  {
    id: 'voice-agent',
    name: '语音客服 Bot',
    summary: '语音菜单、语音工单、回拨队列、坐席认领、话术与音频回复；不做电话外呼与 ASR',
  },
]
