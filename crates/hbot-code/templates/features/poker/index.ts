// 抽扑克：纯随机娱乐包，不碰 KV、网络和平台动作。
//
// `/抽扑克` 抽一张，`/poker 3` 抽三张，`/发牌 5` 抽五张；最多 5 张。
import { reply, type FeatureModule } from 'hbot';

const SUITS = ['♠', '♥', '♣', '♦'] as const;
const RANKS = ['A', '2', '3', '4', '5', '6', '7', '8', '9', '10', 'J', 'Q', 'K'] as const;
const MAX_CARDS = 5;

function parseCount(args: string): number | null {
  const text = args.trim();
  if (text === '') return 1;
  if (!/^\d{1,2}$/.test(text)) return null;
  const count = Number(text);
  return count >= 1 && count <= MAX_CARDS ? count : null;
}

function draw(count: number): string[] {
  const deck: string[] = [];
  for (const suit of SUITS) {
    for (const rank of RANKS) {
      deck.push(suit + rank);
    }
  }
  for (let index = deck.length - 1; index > 0; index -= 1) {
    const swap = Math.floor(Math.random() * (index + 1));
    const current = deck[index];
    const other = deck[swap];
    if (current === undefined || other === undefined) continue;
    deck[index] = other;
    deck[swap] = current;
  }
  return deck.slice(0, count);
}

export const pokerFeature: FeatureModule = {
  id: 'poker',
  async onMessage(ctx) {
    const count = parseCount(ctx.command?.args ?? '');
    if (count === null) {
      reply('用法：/抽扑克、/poker 3、/发牌 5。一次抽 1–' + MAX_CARDS + ' 张。');
      return;
    }
    reply('抽到：' + draw(count).join('、') + '。');
  },
};

export default pokerFeature;
