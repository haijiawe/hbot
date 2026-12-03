// 缩写释义：本地 20 条网络缩写，不接 nbnhhsh API。
//
// `/缩写 yyds` 查一条；没有参数时列出词表。只覆盖常见、非低俗的缩写，
// 不猜测未收录的字母组合，也不生成新词。
import { reply, type FeatureModule } from 'hbot';

interface Entry {
  key: string;
  meaning: string;
}

const ENTRIES: Entry[] = [
  { key: 'yyds', meaning: '永远的神，用来夸人或夸作品。' },
  { key: 'xswl', meaning: '笑死我了。' },
  { key: 'nsdd', meaning: '你说得对。' },
  { key: 'u1s1', meaning: '有一说一，表示客观地说。' },
  { key: 'awsl', meaning: '啊我死了，表达被可爱或感动击中。' },
  { key: 'dbq', meaning: '对不起。' },
  { key: 'zqsg', meaning: '真情实感。' },
  { key: 'kdl', meaning: '磕到了，表示被某对关系或互动甜到。' },
  { key: 'xdm', meaning: '兄弟们，泛称群友。' },
  { key: 'jrm', meaning: '家人们，泛称群友。' },
  { key: 'bhys', meaning: '不好意思。' },
  { key: 'pyq', meaning: '朋友圈。' },
  { key: 'yygq', meaning: '阴阳怪气，指不直接表达不满。' },
  { key: 'srds', meaning: '虽然但是，表示转折。' },
  { key: 'gkd', meaning: '搞快点，催进度。' },
  { key: 'emo', meaning: '情绪低落，常用于自嘲。' },
  { key: 'pua', meaning: '原指搭讪术，现在常指关系中的精神控制，属负面行为。' },
  { key: 'kpi', meaning: '关键绩效指标。' },
  { key: '996', meaning: '早九点到晚九点、每周六天的工作制。' },
  { key: 'dd', meaning: '顶顶，表示把帖子或消息顶上去。' },
];

export const nbnhhshFeature: FeatureModule = {
  id: 'nbnhhsh',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim().toLowerCase();
    if (query === '') {
      reply('本地缩写词表（' + ENTRIES.length + ' 条）：' + ENTRIES.map((entry) => entry.key).join(' / '));
      return;
    }

    const hit = ENTRIES.find((entry) => entry.key === query);
    if (hit === undefined) {
      reply('本地词表没有「' + query + '」。可以发 /缩写 查看已收录的词。');
      return;
    }
    reply(hit.key + '：' + hit.meaning);
  },
};

export default nbnhhshFeature;
