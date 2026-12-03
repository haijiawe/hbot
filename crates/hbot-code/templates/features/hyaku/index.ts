// 百人一首：本地收录 10 首公版和歌，附中文意译。
//
// 不是全 100 首，也不是学术译本；原文用常见表记，中文只做简短意译。
// `/百人一首` 随机一首，`/百人一首 1` 按序号查看，也支持按歌人名字查。
import { reply, type FeatureModule } from 'hbot';

interface Waka {
  index: number;
  poet: string;
  text: string;
  translation: string;
}

const WAKA: Waka[] = [
  {
    index: 1,
    poet: '天智天皇',
    text: '秋の田の かりほの庵の 苫をあらみ わが衣手は 露に濡つつも',
    translation: '秋日田边的草庵，苫草稀疏，衣袖被露水打湿。',
  },
  {
    index: 2,
    poet: '持統天皇',
    text: '春過ぎて 夏来にけらし 白妙の 衣干すてふ 天の香具山',
    translation: '春天过去，夏天似乎来了；传说香具山晾着白衣。',
  },
  {
    index: 3,
    poet: '柿本人麻呂',
    text: '足引きの 山鳥の尾の しだり尾の 長々し夜を ひとりかも寝む',
    translation: '像山鸟长尾一样漫长的夜，只能独自入睡。',
  },
  {
    index: 4,
    poet: '山部赤人',
    text: '田子の浦に うち出でて見れば 白妙の 富士の高嶺に 雪は降りつつ',
    translation: '走出田子浦远望，富士高峰上雪正落下。',
  },
  {
    index: 5,
    poet: '猿丸大夫',
    text: '奥山に 紅葉踏み分け 鳴く鹿の 声聞く時ぞ 秋は悲しき',
    translation: '深山踏开红叶，听见鹿鸣时，才觉得秋最悲。',
  },
  {
    index: 6,
    poet: '中納言家持',
    text: 'かささぎの 渡せる橋に おく霜の 白きを見れば 夜ぞ更けにける',
    translation: '鹊桥般的渡桥凝霜发白，夜已经深了。',
  },
  {
    index: 7,
    poet: '安倍仲麻呂',
    text: '天の原 ふりさけ見れば 春日なる 三笠の山に 出でし月かも',
    translation: '仰望长空，那轮月可是从春日三笠山升起的？',
  },
  {
    index: 8,
    poet: '喜撰法師',
    text: 'わが庵は 都のたつみ しかぞ住む 世をうぢ山と 人はいふなり',
    translation: '我的草庵在都城东南，人们却把这座山叫忧世山。',
  },
  {
    index: 9,
    poet: '小野小町',
    text: '花の色は 移りにけりな いたづらに わが身世にふる ながめせしまに',
    translation: '花色已经褪去，我在这世上虚度，只剩雨中凝望。',
  },
  {
    index: 10,
    poet: '蝉丸',
    text: 'これやこの 行くも帰るも 別れては 知るも知らぬも 逢坂の関',
    translation: '去的人、回的人，相识与不相识，都在逢坂关分别又相遇。',
  },
];

function format(waka: Waka): string {
  return (
    '第 ' +
    waka.index +
    ' 首 · ' +
    waka.poet +
    '\n' +
    waka.text +
    '\n意译：' +
    waka.translation
  );
}

export const hyakuFeature: FeatureModule = {
  id: 'hyaku',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      const random = WAKA[Math.floor(Math.random() * WAKA.length)] ?? WAKA[0];
      if (random === undefined) return;
      reply(format(random) + '\n（本地 10 首选译，不是全 100 首。）');
      return;
    }

    const index = /^\d+$/.test(query) ? Number(query) : null;
    const hit =
      index === null
        ? WAKA.find((waka) => waka.poet.includes(query) || query.includes(waka.poet))
        : WAKA.find((waka) => waka.index === index);
    if (hit === undefined) {
      reply('没有找到「' + query + '」。可用序号 1–10，或歌人名字，例如 /百人一首 1。');
      return;
    }

    reply(format(hit) + '\n（本地 10 首选译，不是全 100 首。）');
  },
};

export default hyakuFeature;
