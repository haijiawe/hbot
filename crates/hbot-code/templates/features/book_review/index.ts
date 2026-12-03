// 书评：本地公版书摘 + 一句短评，不接豆瓣/微信读书，也不抓取书评。
//
// `/书评` 随机一条，`/书评 论语` 按书名或篇名查；只是阅读提示，不是完整书评。
import { reply, type FeatureModule } from 'hbot';

interface Review {
  book: string;
  quote: string;
  note: string;
}

const REVIEWS: Review[] = [
  {
    book: '论语',
    quote: '学而时习之，不亦说乎？有朋自远方来，不亦乐乎？',
    note: '把学习、实践和朋友来访放在一起，说的是日常里的乐。',
  },
  {
    book: '道德经',
    quote: '上善若水，水善利万物而不争。',
    note: '用水的低处和不争，讲一种不抢位置的做事方式。',
  },
  {
    book: '庄子·养生主',
    quote: '吾生也有涯，而知也无涯。',
    note: '生命有限而知识无边；后半句常被忽略，庄子并不鼓励盲目追知识。',
  },
  {
    book: '报任安书',
    quote: '人固有一死，或重于泰山，或轻于鸿毛。',
    note: '司马迁谈生死价值，重点在“为什么活下来写完这本书”。',
  },
  {
    book: '岳阳楼记',
    quote: '先天下之忧而忧，后天下之乐而乐。',
    note: '把个人情绪放到更大的公共责任之后，是这篇记最出名的一句。',
  },
  {
    book: '醉翁亭记',
    quote: '醉翁之意不在酒，在乎山水之间也。',
    note: '欧阳修写的是被贬后的自处：喝酒是引子，山水和朋友才是正文。',
  },
  {
    book: '前赤壁赋',
    quote: '寄蜉蝣于天地，渺沧海之一粟。',
    note: '苏轼把个体放到天地尺度里看，短暂感反而带来一点松弛。',
  },
  {
    book: '红楼梦',
    quote: '世事洞明皆学问，人情练达即文章。',
    note: '曹雪芹把“会看人、会处事”也当成学问，不只是读书写诗。',
  },
  {
    book: '水浒传',
    quote: '路见不平，拔刀相助。',
    note: '一句江湖伦理，重点在“见不平”之后的行动，不是逞强。',
  },
  {
    book: '西游记',
    quote: '心生，种种魔生；心灭，种种魔灭。',
    note: '取经路上的妖魔常被读成心念的投射，先安顿心，再谈降妖。',
  },
];

function format(review: Review): string {
  return '《' + review.book + '》\n“' + review.quote + '”\n短评：' + review.note;
}

export const bookReviewFeature: FeatureModule = {
  id: 'book_review',
  async onMessage(ctx) {
    const query = (ctx.command?.args ?? '').trim();
    if (query === '') {
      const random = REVIEWS[Math.floor(Math.random() * REVIEWS.length)] ?? REVIEWS[0];
      if (random === undefined) return;
      reply(format(random) + '\n（本地公版书摘，不是完整书评。）');
      return;
    }

    const hit = REVIEWS.find(
      (review) => review.book.includes(query) || query.includes(review.book),
    );
    if (hit === undefined) {
      reply(
        '没有找到「' +
          query +
          '」。可用：' +
          REVIEWS.map((review) => review.book).join(' / ') +
          '。',
      );
      return;
    }

    reply(format(hit) + '\n（本地公版书摘，不是完整书评。）');
  },
};

export default bookReviewFeature;
