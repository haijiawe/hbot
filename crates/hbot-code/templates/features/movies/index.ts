// 猫眼电影列表：只读公开的今日/预售接口，返回文本，不抓海报、不登录。
//
// 默认关闭。打开前把 `m.maoyan.com` 加进 `permissions.http`。
import { reply, type FeatureModule } from 'hbot';

const MAX_RESULTS = 5;

interface Movie {
  id?: unknown;
  nm?: unknown;
  sc?: unknown;
  star?: unknown;
  rt?: unknown;
  cat?: unknown;
  showInfo?: unknown;
  version?: unknown;
  wish?: unknown;
  watched?: unknown;
  comingTitle?: unknown;
}

interface MovieResponse {
  movieList?: Movie[];
  coming?: Movie[];
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function numberText(value: unknown): string {
  const number = Number(value);
  if (!Number.isFinite(number) || number <= 0) return '暂无';
  return number.toFixed(1);
}

function countText(value: unknown): string {
  const number = Number(value);
  if (!Number.isFinite(number) || number <= 0) return '0';
  if (number >= 100000000) return (number / 100000000).toFixed(1) + '亿';
  if (number >= 10000) return (number / 10000).toFixed(1) + '万';
  return String(Math.trunc(number));
}

function modeOf(commandName: string, args: string): 'today' | 'coming' | '' {
  if (commandName === '今日电影') return 'today';
  if (commandName === '预售电影') return 'coming';
  const text = args.toLowerCase();
  if (text.includes('预售') || text.includes('即将') || text.includes('coming')) return 'coming';
  if (text.includes('今日') || text.includes('正在') || text.includes('today')) return 'today';
  return '';
}

function lineOf(movie: Movie, index: number, coming: boolean): string {
  const name = textOf(movie.nm, 80) || '(未命名电影)';
  const score = numberText(movie.sc);
  const category =
    textOf(movie.cat, 60) || textOf(movie.showInfo, 80) || textOf(movie.version, 40) || '类型/排片未知';
  const release = textOf(coming ? movie.comingTitle : movie.rt, 60) || '上映时间未知';
  const star = textOf(movie.star, 100) || '主演未知';
  const heat = '想看：' + countText(movie.wish);
  const id = Number(movie.id);
  const link = Number.isFinite(id) && id > 0 ? '\n   https://www.maoyan.com/films/' + String(id) : '';
  return (
    String(index + 1) +
    '. ' +
    name +
    '（' +
    score +
    '）\n   类型/排片：' +
    category +
    '｜' +
    release +
    '\n   主演：' +
    star +
    '｜' +
    heat +
    link
  );
}

export const moviesFeature: FeatureModule = {
  id: 'movies',
  async onMessage(ctx) {
    const commandName = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const mode = modeOf(commandName, args);
    if (mode === '') {
      reply('用法：/今日电影 或 /预售电影；只读取猫眼公开列表，返回前 5 条文本。');
      return;
    }

    const coming = mode === 'coming';
    const url = coming
      ? 'https://m.maoyan.com/ajax/comingList?token='
      : 'https://m.maoyan.com/ajax/movieOnInfoList';
    try {
      const response = await ctx.http.get(url, {
        timeoutMs: 8000,
        headers: {
          Accept: 'application/json',
          'User-Agent':
            'Mozilla/5.0 (Linux; Android 6.0; Nexus 5 Build/MRA58N) AppleWebKit/537.36 ' +
            '(KHTML, like Gecko) Chrome/86.0.4240.198 Mobile Safari/537.36',
        },
      });
      if (response.status !== 200) {
        reply('猫眼接口返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as MovieResponse;
      const list = coming ? data.coming : data.movieList;
      if (!Array.isArray(list) || list.length === 0) {
        reply(coming ? '猫眼当前没有预售电影列表。' : '猫眼当前没有今日电影列表。');
        return;
      }
      const sorted = list
        .slice()
        .sort((left, right) => {
          const scoreDiff = Number(right.sc) - Number(left.sc);
          if (Number.isFinite(scoreDiff) && scoreDiff !== 0) return scoreDiff;
          const leftHeat = Number(coming ? left.wish : left.watched);
          const rightHeat = Number(coming ? right.wish : right.watched);
          return (Number.isFinite(rightHeat) ? rightHeat : 0) - (Number.isFinite(leftHeat) ? leftHeat : 0);
        })
        .slice(0, MAX_RESULTS);
      const title = coming ? '猫眼预售电影（前 5）' : '猫眼今日电影（前 5）';
      reply(title + '：\n' + sorted.map((movie, index) => lineOf(movie, index, coming)).join('\n'));
    } catch (error) {
      ctx.log('猫眼电影查询失败：' + String(error));
      reply(
        '猫眼电影查询失败：检查 hbot.json 的 permissions.http 是否允许 m.maoyan.com，' +
          '以及本会话是否已打开电影查询。',
      );
    }
  },
};

export default moviesFeature;
