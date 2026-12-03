// 日语语法：10 条基础助词/句型的本地速查卡，不联网、不生成例句。
//
// 内容只覆盖入门常见用法，不替代教材；例句用最简单的现在时/礼貌体。
import { reply, type FeatureModule } from 'hbot';

interface Grammar {
  key: string;
  title: string;
  meaning: string;
  example: string;
  translation: string;
}

const GRAMMAR: Grammar[] = [
  {
    key: 'は',
    title: 'は（主题）',
    meaning: '提示句子的主题，“说到……”。',
    example: 'わたしは学生です。',
    translation: '我是学生。',
  },
  {
    key: 'が',
    title: 'が（主语）',
    meaning: '提示主语，常用来引出新信息或存在的东西。',
    example: '猫がいます。',
    translation: '有一只猫。',
  },
  {
    key: 'を',
    title: 'を（宾语）',
    meaning: '标记动作的直接对象。',
    example: '本を読みます。',
    translation: '读书。',
  },
  {
    key: 'に',
    title: 'に（时间/目的地）',
    meaning: '表示具体时间点、目的地或存在场所。',
    example: '七時に起きます。',
    translation: '七点起床。',
  },
  {
    key: 'で',
    title: 'で（地点/手段）',
    meaning: '表示动作发生的场所，或做事情的手段/工具。',
    example: '図書館で勉強します。',
    translation: '在图书馆学习。',
  },
  {
    key: 'と',
    title: 'と（和/引用）',
    meaning: '表示一起做事的对象，或引用说话内容。',
    example: '友達と行きます。',
    translation: '和朋友一起去。',
  },
  {
    key: 'も',
    title: 'も（也）',
    meaning: '表示“也”，替换主题或主语的助词。',
    example: 'わたしも行きます。',
    translation: '我也去。',
  },
  {
    key: 'の',
    title: 'の（所属/修饰）',
    meaning: '连接两个名词，表示所属、属性或修饰关系。',
    example: 'わたしの本です。',
    translation: '是我的书。',
  },
  {
    key: 'から',
    title: 'から / まで（从/到）',
    meaning: 'から 表示起点，まで 表示终点，可接时间或地点。',
    example: '九時から五時まで働きます。',
    translation: '从九点工作到五点。',
  },
  {
    key: 'て',
    title: 'て形（请求/进行）',
    meaning: 'て形可接ください表示请求，也可构成进行状态。',
    example: 'ちょっと待ってください。',
    translation: '请稍等一下。',
  },
];

export const nihongoFeature: FeatureModule = {
  id: 'nihongo',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      reply(
        '日语语法速查（共 ' +
          GRAMMAR.length +
          ' 条）：' +
          GRAMMAR.map((item) => item.key).join(' / ') +
          '\n发 /日语语法 は 查看。',
      );
      return;
    }

    const hit = GRAMMAR.find(
      (item) => item.key === query || item.title.includes(query) || query.includes(item.key),
    );
    if (hit === undefined) {
      reply('没有找到「' + query + '」。可用：' + GRAMMAR.map((item) => item.key).join(' / '));
      return;
    }

    reply(
      '【' +
        hit.title +
        '】\n作用：' +
        hit.meaning +
        '\n例句：' +
        hit.example +
        '\n翻译：' +
        hit.translation,
    );
  },
};

export default nihongoFeature;
