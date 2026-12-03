// 随机小说片段：内置公版古典小说开头，不依赖任何站点登录态。
//
// 原 ZeroBot `novel` 从小说站抓章节；本站没有稳定公开源，也涉及版权与反爬，
// 所以这里只保留“随机给一段小说文字”的可观察行为，并明确来源是公版文本。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

type Excerpt = { title: string; text: string };

const EXCERPTS: Excerpt[] = [
  {
    title: '《三国演义》',
    text: '话说天下大势，分久必合，合久必分。周末七国分争，并入于秦；及秦灭之后，楚、汉分争，又并入于汉。',
  },
  {
    title: '《西游记》',
    text: '混沌未分天地乱，茫茫渺渺无人见。自从盘古破鸿蒙，开辟从兹清浊辨。覆载群生仰至仁，发明万物皆成善。',
  },
  {
    title: '《水浒传》',
    text: '纷纷五代乱离间，一旦云开复见天。草木百年新雨露，车书万里旧江山。寻常巷陌陈罗绮，几处楼台奏管弦。',
  },
  {
    title: '《红楼梦》',
    text: '此开卷第一回也。作者自云：因曾历过一番梦幻之后，故将真事隐去，而借“通灵”之说，撰此《石头记》一书也。',
  },
  {
    title: '《儒林外史》',
    text: '人生南北多歧路，将相神仙，也要凡人做。百代兴亡朝复暮，江风吹倒前朝树。',
  },
  {
    title: '《聊斋志异》',
    text: '披萝带荔，三闾氏感而为骚；牛鬼蛇神，长爪郎吟而成癖。自鸣天籁，不择好音，有由然矣。',
  },
];

export const novelFeature: FeatureModule = {
  id: 'novel',
  async onMessage(ctx: MessageCtx) {
    const requested = (ctx.command?.args ?? '').trim();
    if (requested !== '') {
      const hit = EXCERPTS.find((item) => item.title.includes(requested));
      if (hit) {
        reply(hit.title + '\n' + hit.text);
        return;
      }
    }
    const excerpt = EXCERPTS[Math.floor(Math.random() * EXCERPTS.length)] as Excerpt;
    reply(excerpt.title + '\n' + excerpt.text);
  },
};

export default novelFeature;
