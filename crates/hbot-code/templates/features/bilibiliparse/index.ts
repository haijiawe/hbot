// B 站视频解析：只读公开视频信息，不下载视频、不携带登录 Cookie。
//
// 默认关闭。打开前把 `api.bilibili.com` 加进 `permissions.http`。
// 支持 `/b站 BV1xx...`、`/b站 av123`，也接受包含 BV/av 号的视频链接。
import { reply, type FeatureModule } from 'hbot';

const MAX_INPUT_CHARS = 300;

interface BilibiliVideo {
  bvid?: unknown;
  title?: unknown;
  owner?: { name?: unknown };
  stat?: { view?: unknown; like?: unknown };
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function videoIdOf(input: string): { kind: 'bvid' | 'aid'; value: string } | null {
  const bv = input.match(/BV[0-9A-Za-z]{10}/);
  if (bv !== null) return { kind: 'bvid', value: bv[0] };
  const av = input.match(/(?:^|[^a-z0-9])av(\d{1,20})/i);
  if (av !== null) return { kind: 'aid', value: av[1] ?? '' };
  return null;
}

export const bilibiliparseFeature: FeatureModule = {
  id: 'bilibiliparse',
  async onMessage(ctx) {
    const input = (ctx.command?.args ?? '').trim().slice(0, MAX_INPUT_CHARS);
    if (input === '') {
      reply('用法：/b站 BV1xx411c7mD，或 /b站 av170001。');
      return;
    }
    const videoId = videoIdOf(input);
    if (videoId === null) {
      reply('没有识别到 BV 号或 av 号。用法：/b站 BV1xx411c7mD。');
      return;
    }

    const query =
      videoId.kind === 'bvid'
        ? 'bvid=' + encodeURIComponent(videoId.value)
        : 'aid=' + encodeURIComponent(videoId.value);
    const url = 'https://api.bilibili.com/x/web-interface/view?' + query;
    try {
      const response = await ctx.http.get(url, {
        timeoutMs: 8000,
        headers: {
          Accept: 'application/json',
          Referer: 'https://www.bilibili.com',
          'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)',
        },
      });
      if (response.status !== 200) {
        reply('B 站返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as {
        code?: unknown;
        message?: unknown;
        data?: BilibiliVideo;
      };
      if (data.code !== 0) {
        const message = textOf(data.message, 80) || '未知错误';
        reply('B 站接口返回错误：' + message + '。');
        return;
      }
      const video = data.data;
      if (video === undefined || video === null) {
        reply('没有解析到视频信息，确认 BV/av 号是否有效。');
        return;
      }
      const title = textOf(video.title, 160) || '(无标题)';
      const owner = textOf(video.owner?.name, 80) || '(未知 UP 主)';
      const views = Number(video.stat?.view);
      const likes = Number(video.stat?.like);
      const bvid = textOf(video.bvid, 20) || (videoId.kind === 'bvid' ? videoId.value : '');
      const link = bvid === '' ? '' : '\nhttps://www.bilibili.com/video/' + bvid;
      reply(
        'B 站视频：' +
          title +
          '\nUP：' +
          owner +
          '\n播放：' +
          (Number.isFinite(views) ? views : 0) +
          ' / 点赞：' +
          (Number.isFinite(likes) ? likes : 0) +
          link,
      );
    } catch (error) {
      ctx.log('B 站解析失败：' + String(error));
      reply(
        'B 站解析失败：检查 hbot.json 的 permissions.http 是否允许 api.bilibili.com，' +
          '以及本会话是否已打开 B 站解析。',
      );
    }
  },
};

export default bilibiliparseFeature;
