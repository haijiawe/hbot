// 抽象话：纯文本替换，不做翻译、不生成图片。
//
// 词表是固定映射；按“长词优先”替换，避免“上班”先被“上”截断。
// 没有引入模型，所以不会根据上下文自由发挥。
import { reply, type FeatureModule } from 'hbot';

const MAX_CHARS = 200;

const MAPPINGS: Array<[string, string]> = [
  ['今天', '今儿'],
  ['上班', '搬砖'],
  ['下班', '收工'],
  ['好累', '累麻了'],
  ['累了', '累麻了'],
  ['吃饭', '干饭'],
  ['没钱', '吃土'],
  ['有钱', '大户人家'],
  ['厉害', '666'],
  ['笑死', '🤣'],
  ['无语', '😅'],
  ['喜欢', '❤️'],
  ['生气', '😡'],
  ['再见', '👋'],
  ['谢谢', '谢邀'],
  ['你好', '宁好'],
  ['好的', '好嘞'],
  ['不行', '达咩'],
  ['可以', '彳亍'],
  ['真的', '尊嘟'],
  ['假的', '假嘟'],
  ['为什么', '为森么'],
  ['什么', '啥'],
  ['怎么', '咋'],
  ['朋友', '友友'],
  ['老师', '劳斯'],
  ['老板', '板板'],
  ['可爱', '可可爱爱'],
  ['漂亮', '好看捏'],
  ['加油', '冲鸭'],
];

const SORTED = [...MAPPINGS].sort((left, right) => right[0].length - left[0].length);

function abstractOf(text: string): string {
  let output = text;
  for (const [from, to] of SORTED) {
    output = output.split(from).join(to);
  }
  return output;
}

export const chouxianghuaFeature: FeatureModule = {
  id: 'chouxianghua',
  async onMessage(ctx) {
    const text = (ctx.command?.args ?? '').trim();
    if (text === '') {
      reply('用法：/抽象话 今天上班好累');
      return;
    }
    if (Array.from(text).length > MAX_CHARS) {
      reply('最多处理 ' + MAX_CHARS + ' 个字符。');
      return;
    }

    const output = abstractOf(text);
    if (output === text) {
      reply('这句话已经很抽象了，没找到可替换的词。');
      return;
    }
    reply('抽象话：' + output);
  },
};

export default chouxianghuaFeature;
