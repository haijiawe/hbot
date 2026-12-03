// 聊天热词：只读本会话最近 50 条历史，做轻量词频统计。
//
// 没有引入分词库：中文按连续汉字的二元组切，英文/数字按单词切。
// 这适合看“最近群里在聊什么”，不是 NLP 关键词抽取，也不统计全量历史。
import { reply, type FeatureModule } from 'hbot';

const LIMIT = 50;
const TOP = 10;
const MIN_COUNT = 2;
const STOPWORDS = new Set([
  '这个',
  '那个',
  '什么',
  '就是',
  '不是',
  '可以',
  '我们',
  '你们',
  '他们',
  '她们',
  '它们',
  '自己',
  '现在',
  '今天',
  '明天',
  '昨天',
  '但是',
  '因为',
  '所以',
  '如果',
  '已经',
  '还是',
  '一个',
  '没有',
  '知道',
  '觉得',
  '真的',
  '这样',
  '那样',
  '这里',
  '那里',
  '起来',
  '一下',
  '有点',
  '然后',
  '而且',
  '或者',
  '不过',
  '其实',
  '可能',
  '应该',
  '需要',
  '这么',
  '那么',
  '怎么',
  '为什么',
  '东西',
  '事情',
  '时候',
  '感觉',
  '比较',
  '非常',
  '特别',
  '一直',
  '一定',
  '一起',
  '出来',
  '进去',
  '回来',
  '过去',
  '以后',
  '以前',
  '大家',
  '别人',
  '哈哈',
  '呵呵',
]);

function add(counts: Map<string, number>, word: string): void {
  if (STOPWORDS.has(word)) return;
  counts.set(word, (counts.get(word) ?? 0) + 1);
}

function countHan(text: string, counts: Map<string, number>): void {
  const runs = text.match(/[\u3400-\u9fff]+/g) ?? [];
  for (const run of runs) {
    const chars = Array.from(run);
    for (let index = 0; index + 1 < chars.length; index += 1) {
      const word = (chars[index] ?? '') + (chars[index + 1] ?? '');
      if (word.length === 2) add(counts, word);
    }
  }
}

function countAscii(text: string, counts: Map<string, number>): void {
  const words = text.toLowerCase().match(/[a-z][a-z0-9_]{1,}/g) ?? [];
  for (const word of words) add(counts, word);
}

export const wordCountFeature: FeatureModule = {
  id: 'word_count',
  async onMessage(ctx) {
    const rows = await ctx.history(LIMIT);
    const counts = new Map<string, number>();
    for (const row of rows) {
      if (row.direction !== 'inbound') continue;
      countHan(row.text, counts);
      countAscii(row.text, counts);
    }

    const entries = [...counts.entries()]
      .filter(([, count]) => count >= MIN_COUNT)
      .sort((left, right) => right[1] - left[1] || left[0].localeCompare(right[0]));

    if (entries.length === 0) {
      reply('最近 ' + rows.length + ' 条消息里还没有重复出现的词。');
      return;
    }

    const lines = entries.slice(0, TOP).map(([word, count], index) => {
      return '  ' + (index + 1) + '. ' + word + '：' + count + ' 次';
    });
    reply(
      '最近 ' +
        rows.length +
        ' 条消息里的高频词（简易二元切词，最多前 ' +
        TOP +
        '）：\n' +
        lines.join('\n'),
    );
  },
};

export default wordCountFeature;
