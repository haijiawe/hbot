// 投胎：纯本地随机文本，不读 KV、不访问网络。
//
// 只组合虚构的地域/身份/天赋，不映射真实国家、民族、宗教或具体人物。
import { reply, type FeatureModule } from 'hbot';

const ERAS = [
  '江南水乡',
  '北方小城',
  '海边渔村',
  '山间村落',
  '草原小镇',
  '沙漠绿洲',
  '未来城市',
  '海上列车',
];

const IDENTITIES = [
  '面馆老板家的孩子',
  '修表匠的学徒',
  '总在图书馆睡着的学生',
  '会修收音机的邻居',
  '开夜班公交的司机',
  '种了很多花的裁缝',
  '在码头画画的年轻人',
  '小镇邮差',
  '旧书店店员',
  '面包房学徒',
  '电台夜间主播',
  '动物园饲养员',
];

const TRAITS = [
  '天生路痴，但运气很好',
  '对数字敏感，对人情迟钝',
  '嘴硬心软',
  '走到哪都能交到朋友',
  '能把普通日子过出滋味',
  '记性差，但记得每顿饭',
  '一紧张就爱讲冷笑话',
  '对声音特别敏感',
  '动手能力很强',
  '总能在旧物里找到宝',
];

const TURNS = [
  '你会有一次说走就走的远行。',
  '你会靠一门手艺吃饭。',
  '你会遇到一个改变你习惯的人。',
  '你会在一件小事上坚持很多年。',
  '你会在某个普通的下午突然想通一件事。',
  '你会养一只脾气很大的猫。',
  '你会在陌生的地方听到熟悉的歌。',
  '你会把一间旧屋子慢慢改成喜欢的样子。',
  '你会错过一班车，却因此认识一个重要的人。',
  '你会在很多年后，想起今天这顿饭。',
];

function pick<T>(items: readonly T[]): T {
  return items[Math.floor(Math.random() * items.length)] as T;
}

export const rebornFeature: FeatureModule = {
  id: 'reborn',
  async onMessage() {
    reply(
      '投胎结果：' +
        pick(ERAS) +
        ' · ' +
        pick(IDENTITIES) +
        '\n天赋：' +
        pick(TRAITS) +
        '\n人生预告：' +
        pick(TURNS) +
        '\n（随机文本，仅供娱乐）',
    );
  },
};

export default rebornFeature;
