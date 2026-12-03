// 点歌：演示「可选外部检索 API」的功能包。
//
// 只返回歌曲信息和网易云链接，不下载、不转存音频。默认关闭，因为打开后需要：
// 1. `hbot.json` 的 `permissions.http` 允许 `music.163.com`；
// 2. 会话面板里把点歌功能打开。
//
// 网易云这个搜索端点不需要登录，但可能限流或改版；它只是模板，换成自建搜索
// 服务时只要改 ENDPOINT 与解析函数。
import { reply, type FeatureModule } from 'hbot';

const ENDPOINT = 'https://music.163.com/api/search/get/web';
const MAX_QUERY_CHARS = 60;
const MAX_RESULTS = 3;

interface Song {
  id?: number | string;
  name?: string;
  artists?: Array<{ name?: string }>;
}

interface SearchResult {
  result?: { songs?: Song[] };
}

function queryOf(args: string): string {
  return args.trim().slice(0, MAX_QUERY_CHARS);
}

function artistNames(song: Song): string {
  const names = (song.artists ?? [])
    .map((artist) => artist.name?.trim() ?? '')
    .filter((name) => name !== '');
  return names.length === 0 ? '未知歌手' : names.join('/');
}

export const musicFeature: FeatureModule = {
  id: 'music',
  async onMessage(ctx) {
    const query = queryOf(ctx.command?.args ?? '');
    if (query === '') {
      reply('用法：/点歌 歌名或歌手');
      return;
    }

    const url =
      ENDPOINT +
      '?csrf_token=&s=' +
      encodeURIComponent(query) +
      '&type=1&offset=0&total=true&limit=' +
      String(MAX_RESULTS);

    try {
      const response = await ctx.http.get(url, { timeoutMs: 8000 });
      if (response.status !== 200) {
        reply('点歌服务返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as SearchResult;
      const songs = (data.result?.songs ?? []).slice(0, MAX_RESULTS);
      if (songs.length === 0) {
        reply('没有搜到「' + query + '」，换个歌名或歌手试试。');
        return;
      }
      const lines = songs.map((song, index) => {
        const id = song.id === undefined ? '' : String(song.id);
        const link = id === '' ? '' : ' https://music.163.com/song?id=' + id;
        return index + 1 + '. ' + (song.name ?? '未知歌曲') + ' - ' + artistNames(song) + link;
      });
      reply('点歌「' + query + '」：\n' + lines.join('\n'));
    } catch (error) {
      ctx.log('点歌查询失败：' + String(error));
      reply(
        '点歌失败：检查 hbot.json 的 permissions.http 是否允许 music.163.com，' +
          '以及本会话是否已打开点歌功能。',
      );
    }
  },
};

export default musicFeature;
