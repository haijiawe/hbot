// 示例知识库：20 条常见问题。真实项目请替换成自己的 FAQ，不要照抄政策。
export interface FaqEntry {
  question: string;
  keywords: string[];
  answer: string;
}

export const FAQ: FaqEntry[] = [
  {
    question: '退款多久到账？',
    keywords: ['退款到账', '退款多久', '钱没到'],
    answer: '到账时间由支付渠道决定；超过页面提示时间请发 /转人工。',
  },
  {
    question: '退款怎么申请？',
    keywords: ['退款', '退钱', '申请退款'],
    answer: '在订单详情提交退款申请；到账时间以支付渠道为准，复杂情况转人工。',
  },
  {
    question: '怎么取消订单？',
    keywords: ['取消订单', '不要了', '取消购买'],
    answer: '未发货可在订单详情申请取消；已发货请走退换货。',
  },
  {
    question: '可以改收货地址吗？',
    keywords: ['改地址', '收货地址', '地址填错'],
    answer: '未发货前可在订单详情尝试修改；已发货请联系人工。',
  },
  {
    question: '多久发货？',
    keywords: ['多久发货', '什么时候发货', '发货时间'],
    answer: '以下单页/订单详情显示的预计发货时间为准，不承诺具体到达时间。',
  },
  {
    question: '物流不动了怎么办？',
    keywords: ['物流', '快递', '不更新'],
    answer: '物流以承运商页面为准；超过 48 小时无更新建议转人工。',
  },
  {
    question: '发票怎么开？',
    keywords: ['发票', '开票', '报销'],
    answer: '在订单详情查看开票入口；类型和抬头以页面可选项为准。',
  },
  {
    question: '优惠券怎么用？',
    keywords: ['优惠券', '券', '满减'],
    answer: '下单时在优惠区选择可用券；是否叠加以结算页为准。',
  },
  {
    question: '会员有什么用？',
    keywords: ['会员', 'VIP', '权益'],
    answer: '会员权益以会员页展示为准；不承诺未列出的权益。',
  },
  {
    question: '支付失败怎么办？',
    keywords: ['支付失败', '付不了', '扣款'],
    answer: '先确认余额/限额，再换支付方式；重复扣款请发 /转人工。',
  },
  {
    question: '可以退换货吗？',
    keywords: ['退换货', '换货', '退货'],
    answer: '在订单详情查看退换货入口；是否符合以页面和人工审核为准。',
  },
  {
    question: '商品参数在哪看？',
    keywords: ['参数', '规格', '商品详情'],
    answer: '在商品详情页查看规格与参数；不确定的型号发 /转人工。',
  },
  {
    question: '价格为什么变了？',
    keywords: ['价格', '涨价', '降价'],
    answer: '价格以下单时结算页为准；活动变化不补差价，具体转人工。',
  },
  {
    question: '配送到哪些地区？',
    keywords: ['配送范围', '送到', '地区'],
    answer: '以结算页可选地址为准；不支持的地区会提示。',
  },
  {
    question: '售后找谁？',
    keywords: ['售后', '维修', '保修'],
    answer: '在订单详情提交售后；保修范围以商品页和人工审核为准。',
  },
  {
    question: '包装或赠品少了吗？',
    keywords: ['包装', '赠品', '少了'],
    answer: '先拍照留存并核对装箱单；确认缺失请发 /转人工。',
  },
  {
    question: '账号怎么登录？',
    keywords: ['登录', '登不上', '账号'],
    answer: '先确认账号和网络；验证码/密码问题请发 /转人工，不要索要密码。',
  },
  {
    question: '客服什么时候在线？',
    keywords: ['客服时间', '人工时间', '工作时间'],
    answer: '人工时间以页面公告为准；非工作时间可以先留言。',
  },
  {
    question: '你们怎么保护隐私？',
    keywords: ['隐私', '个人信息', '数据'],
    answer: '不索要密码/验证码；隐私处理以平台隐私政策为准。',
  },
  {
    question: '怎么查订单？',
    keywords: ['查订单', '订单号', '我的订单'],
    answer: '在「我的订单」里查看订单和物流；以页面显示为准。',
  },
];

export function findFaq(text: string): FaqEntry | null {
  const normalized = text.toLowerCase();
  for (const entry of FAQ) {
    for (const keyword of entry.keywords) {
      if (normalized.includes(keyword.toLowerCase())) return entry;
    }
  }
  return null;
}
