// 塔罗牌：纯文本娱乐包，不碰网络、不需要平台动作。
//
// `/塔罗` 抽一张，随机正位/逆位；`/解塔罗 愚者` 查牌义。
// 牌义只做娱乐提示，不声称预测未来；不生成图片，避免引入外部图源。
import { reply, type FeatureModule } from 'hbot';

interface Card {
  name: string;
  upright: string;
  reversed: string;
}

const CARDS: Card[] = [
  { name: '愚者', upright: '新的开始、好奇心、轻装上路。', reversed: '鲁莽、准备不足、逃避责任。' },
  { name: '魔术师', upright: '资源齐备、主动创造、把想法落地。', reversed: '眼高手低、工具用错、沟通失真。' },
  { name: '女祭司', upright: '直觉、观察、先别急着表态。', reversed: '忽视直觉、信息不透明、过度猜测。' },
  { name: '女皇', upright: '滋养、丰盛、把生活照顾好。', reversed: '过度付出、依赖、忽略自己的边界。' },
  { name: '皇帝', upright: '秩序、规则、承担管理责任。', reversed: '控制欲、僵化、权威失灵。' },
  { name: '教皇', upright: '学习、传统、向可信的人请教。', reversed: '教条、盲从、形式大于内容。' },
  { name: '恋人', upright: '选择、连接、价值观一致。', reversed: '犹豫、关系失衡、回避选择。' },
  { name: '战车', upright: '推进、自律、把方向握在手里。', reversed: '失控、内耗、用力过猛。' },
  { name: '力量', upright: '耐心、温柔的坚持、驯服冲动。', reversed: '自我怀疑、情绪压过理性。' },
  { name: '隐士', upright: '独处、复盘、寻找自己的答案。', reversed: '封闭、拖延、拒绝求助。' },
  { name: '命运之轮', upright: '周期变化、机会转动、顺势而为。', reversed: '时机未到、重复旧模式、抗拒变化。' },
  { name: '正义', upright: '权衡、规则、为选择负责。', reversed: '偏见、双重标准、逃避后果。' },
  { name: '倒吊人', upright: '换个角度、暂停、主动等待。', reversed: '无谓牺牲、卡住不动、拖延决定。' },
  { name: '死神', upright: '结束与更新、放下旧阶段。', reversed: '不肯结束、反复纠缠、害怕改变。' },
  { name: '节制', upright: '平衡、节奏、把冲突调成可合作。', reversed: '失衡、过度、急于求成。' },
  { name: '恶魔', upright: '欲望、依赖、看清交换条件。', reversed: '松绑、戒断、重新拿回选择权。' },
  { name: '高塔', upright: '突发变化、旧结构被打破。', reversed: '延迟的崩塌、勉强维持、害怕重建。' },
  { name: '星星', upright: '希望、修复、长期主义。', reversed: '失望、信心不足、目标太远。' },
  { name: '月亮', upright: '不确定、潜意识、别把猜测当事实。', reversed: '迷雾散开、真相浮现、焦虑减轻。' },
  { name: '太阳', upright: '清晰、活力、事情摊在阳光下。', reversed: '短暂低落、过度乐观、光被遮住。' },
  { name: '审判', upright: '复盘、召唤、做一次真正的决定。', reversed: '自责、逃避复盘、重复旧错。' },
  { name: '世界', upright: '完成、整合、进入下一段。', reversed: '收尾未完成、缺一块、迟迟不结项。' },
];

function draw(): string {
  const card = CARDS[Math.floor(Math.random() * CARDS.length)];
  if (card === undefined) return '塔罗牌暂时抽不出来，请再试一次。';
  const reversed = Math.random() < 0.5;
  const meaning = reversed ? card.reversed : card.upright;
  return '【' + card.name + '·' + (reversed ? '逆位' : '正位') + '】\n' + meaning;
}

export const tarotFeature: FeatureModule = {
  id: 'tarot',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    if (name === '解塔罗') {
      if (args === '') {
        reply('用法：/解塔罗 愚者。可查：' + CARDS.map((card) => card.name).join('、') + '。');
        return;
      }
      const card = CARDS.find((item) => item.name === args);
      if (card === undefined) {
        reply('没有找到「' + args + '」。可查：' + CARDS.map((item) => item.name).join('、') + '。');
        return;
      }
      reply('【' + card.name + '】\n正位：' + card.upright + '\n逆位：' + card.reversed);
      return;
    }
    reply(draw());
  },
};

export default tarotFeature;
