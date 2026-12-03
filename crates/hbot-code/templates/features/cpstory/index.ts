// CP 短打：用户给两个名字，随机套一个原创短故事模板。
//
// 纯文本、无状态；不读取用户资料，也不生成图片。故事模板是项目自带的，
// 只用于群聊娱乐，不代表真实关系。
import { reply, type FeatureModule } from 'hbot';

const TEMPLATES = [
  '在另一个世界，{a}是凌晨便利店的店长，{b}是每天来买同一款饭团的人。',
  '{a}负责把生活过得乱七八糟，{b}负责在后面收拾，两个人居然配合得很好。',
  '{a}和{b}被困在同一部电梯里，最后一起迟到，却都觉得今天运气不错。',
  '{a}写了一张纸条给{b}，上面只有三个字：先吃饭。',
  '{a}和{b}在雨里共撑一把伞，伞太小，两个人都湿了半边。',
  '{a}教{b}打游戏，{b}教{a}早睡，最后两个人都没学会。',
  '{a}和{b}合租了一间房，冰箱上贴满了谁该倒垃圾的便签。',
  '{a}在旧书里翻到一张车票，终点站正好是{b}的家乡。',
  '{a}和{b}约好一起减肥，第一站是楼下的烧烤摊。',
  '{a}失眠的时候会给{b}发消息，{b}第二天早上才回：昨晚睡着了。',
  '{a}和{b}在同一个路口等红灯，绿灯亮起时，两个人走了同一个方向。',
  '{a}把{b}的名字写进了一首歌里，但只有副歌部分能听清。',
];

function namesOf(args: string): string[] {
  return args
    .split(/\s+|[，,、×xX|]+/)
    .map((item) => item.trim())
    .filter((item) => item !== '')
    .slice(0, 2);
}

export const cpstoryFeature: FeatureModule = {
  id: 'cpstory',
  async onMessage(ctx) {
    const names = namesOf(ctx.command?.args ?? '');
    if (names.length !== 2) {
      reply('用法：/cp 小明 小红。给两个名字，我写一段随机短打。');
      return;
    }
    const [a, b] = names as [string, string];
    if (a.length > 20 || b.length > 20) {
      reply('名字最多 20 个字。');
      return;
    }

    const template = TEMPLATES[Math.floor(Math.random() * TEMPLATES.length)] as string;
    const story = template.split('{a}').join(a).split('{b}').join(b);
    reply('CP 短打：' + a + ' × ' + b + '\n' + story + '\n（随机模板，仅供娱乐）');
  },
};

export default cpstoryFeature;
