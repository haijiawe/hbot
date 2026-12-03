// B 站公开信息：用户卡 + 视频信息，不登录、不读私信/动态。
//
// 默认关闭。打开前把 `api.bilibili.com` 加进 `permissions.http`。
import { reply, type FeatureModule } from 'hbot';

const MAX_INPUT_CHARS = 200;

interface UserCard {
  name?: unknown;
  mid?: unknown;
  sign?: unknown;
  level_info?: { current_level?: unknown };
}

interface CardResponse {
  code?: unknown;
  message?: unknown;
  data?: {
    card?: UserCard;
    follower?: unknown;
    following?: unknown;
    archive_count?: unknown;
  };
}

interface VideoOwner {
  name?: unknown;
  mid?: unknown;
}

interface VideoStat {
  view?: unknown;
  danmaku?: unknown;
  like?: unknown;
  coin?: unknown;
  favorite?: unknown;
  share?: unknown;
}

interface VideoData {
  bvid?: unknown;
  aid?: unknown;
  title?: unknown;
  owner?: VideoOwner;
  stat?: VideoStat;
  duration?: unknown;
  pubdate?: unknown;
  desc?: unknown;
  tname?: unknown;
  tname_v2?: unknown;
}

interface ViewResponse {
  code?: unknown;
  message?: unknown;
  data?: VideoData;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function compactNumber(value: unknown): string {
  const number = Number(value);
  if (!Number.isFinite(number) || number < 0) return '未知';
  if (number >= 100000000) return (number / 100000000).toFixed(1) + '亿';
  if (number >= 10000) return (number / 10000).toFixed(1) + '万';
  return String(Math.trunc(number));
}

function durationText(value: unknown): string {
  const total = Math.max(0, Math.trunc(Number(value) || 0));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  const pad = (part: number) => String(part).padStart(2, '0');
  return hours > 0 ? String(hours) + ':' + pad(minutes) + ':' + pad(seconds) : String(minutes) + ':' + pad(seconds);
}

function dateText(value: unknown): string {
  const seconds = Number(value);
  if (!Number.isFinite(seconds) || seconds <= 0) return '未知';
  return new Date(seconds * 1000).toISOString().slice(0, 10);
}

function midOf(input: string): string {
  const match = input.match(/(?:space\.bilibili\.com\/)?(\d{1,20})/);
  return match?.[1] ?? '';
}

function videoOf(input: string): { bvid: string; aid: string } {
  const bvid = input.match(/BV[0-9A-Za-z]{10}/)?.[0] ?? '';
  if (bvid !== '') return { bvid, aid: '' };
  const av = input.match(/\bav(\d{1,20})\b/i)?.[1] ?? '';
  if (av !== '') return { bvid: '', aid: av };
  const aid = input.match(/[?&]aid=(\d{1,20})/)?.[1] ?? '';
  return { bvid: '', aid };
}

async function replyUserCard(ctx: Parameters<FeatureModule['onMessage']>[0], mid: string): Promise<void> {
  try {
    const response = await ctx.http.get(
      'https://api.bilibili.com/x/web-interface/card?mid=' + encodeURIComponent(mid),
      {
        timeoutMs: 8000,
        headers: {
          Accept: 'application/json',
          Referer: 'https://www.bilibili.com',
          'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)',
        },
      },
    );
    if (response.status !== 200) {
      reply('B 站用户接口返回 HTTP ' + response.status + '，稍后再试。');
      return;
    }
    const data = JSON.parse(response.body) as CardResponse;
    if (data.code !== 0) {
      reply('B 站用户接口返回错误：' + (textOf(data.message, 80) || '未知错误') + '。');
      return;
    }
    const card = data.data?.card;
    if (card === undefined || card === null) {
      reply('没有找到这个 UID 的公开用户卡。');
      return;
    }
    const name = textOf(card.name, 80) || '(未命名用户)';
    const realMid = textOf(card.mid, 20) || mid;
    const level = Number(card.level_info?.current_level);
    const fans = Number(data.data?.follower);
    const following = Number(data.data?.following);
    const archives = Number(data.data?.archive_count);
    const sign = textOf(card.sign, 160) || '（无签名）';
    const lines = [
      'B 站用户：' + name,
      'UID：' + realMid,
      '等级：' + (Number.isFinite(level) ? String(level) : '未知'),
      '粉丝：' + (Number.isFinite(fans) ? String(fans) : '未知') +
        ' / 关注：' + (Number.isFinite(following) ? String(following) : '未知') +
        ' / 投稿：' + (Number.isFinite(archives) ? String(archives) : '未知'),
      '签名：' + sign,
      'https://space.bilibili.com/' + realMid,
    ];
    reply(lines.join('\n'));
  } catch (error) {
    ctx.log('B 站用户信息查询失败：' + String(error));
    reply(
      'B 站用户信息查询失败：检查 hbot.json 的 permissions.http 是否允许 api.bilibili.com，' +
        '以及本会话是否已打开 B 站公开信息。',
    );
  }
}

async function replyVideo(
  ctx: Parameters<FeatureModule['onMessage']>[0],
  video: { bvid: string; aid: string },
): Promise<void> {
  const query = video.bvid !== '' ? 'bvid=' + encodeURIComponent(video.bvid) : 'aid=' + encodeURIComponent(video.aid);
  try {
    const response = await ctx.http.get('https://api.bilibili.com/x/web-interface/view?' + query, {
      timeoutMs: 8000,
      headers: {
        Accept: 'application/json',
        Referer: 'https://www.bilibili.com',
        'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)',
      },
    });
    if (response.status !== 200) {
      reply('B 站视频接口返回 HTTP ' + response.status + '，稍后再试。');
      return;
    }
    const data = JSON.parse(response.body) as ViewResponse;
    if (data.code !== 0 || data.data === undefined || data.data === null) {
      reply('B 站视频接口返回错误：' + (textOf(data.message, 80) || '未知错误') + '。');
      return;
    }
    const videoData = data.data;
    const bvid = textOf(videoData.bvid, 20) || video.bvid;
    const title = textOf(videoData.title, 120) || '(未命名视频)';
    const owner = textOf(videoData.owner?.name, 60) || '未知 UP 主';
    const ownerMid = textOf(videoData.owner?.mid, 20);
    const stat = videoData.stat;
    const category = textOf(videoData.tname_v2, 40) || textOf(videoData.tname, 40) || '未知分区';
    const descRaw = typeof videoData.desc === 'string' ? videoData.desc : '';
    const desc = textOf(descRaw.replace(/\s+/g, ' '), 160) || '（无简介）';
    const lines = [
      'B 站视频：' + title,
      'UP 主：' + owner + (ownerMid === '' ? '' : '（UID ' + ownerMid + '）'),
      '播放：' + compactNumber(stat?.view) +
        ' / 弹幕：' + compactNumber(stat?.danmaku) +
        ' / 点赞：' + compactNumber(stat?.like),
      '投币：' + compactNumber(stat?.coin) +
        ' / 收藏：' + compactNumber(stat?.favorite) +
        ' / 分享：' + compactNumber(stat?.share),
      '时长：' + durationText(videoData.duration) + '｜分区：' + category + '｜发布：' + dateText(videoData.pubdate),
      '简介：' + desc,
      'https://www.bilibili.com/video/' + bvid,
    ];
    reply(lines.join('\n'));
  } catch (error) {
    ctx.log('B 站视频查询失败：' + String(error));
    reply(
      'B 站视频查询失败：检查 hbot.json 的 permissions.http 是否允许 api.bilibili.com，' +
        '以及本会话是否已打开 B 站公开信息。',
    );
  }
}

export const bilibiliFeature: FeatureModule = {
  id: 'bilibili',
  async onMessage(ctx) {
    const commandName = ctx.command?.name ?? '';
    const input = (ctx.command?.args ?? '').trim().slice(0, MAX_INPUT_CHARS);
    const video = videoOf(input);
    const wantsVideo =
      commandName === 'bili视频' ||
      commandName === 'bvid' ||
      video.bvid !== '' ||
      video.aid !== '';

    if (wantsVideo) {
      if (video.bvid === '' && video.aid === '') {
        reply('用法：/bili视频 BV1GJ411x7h7，或 /bvid BV1GJ411x7h7；只读取公开视频信息。');
        return;
      }
      await replyVideo(ctx, video);
      return;
    }

    if (input === '') {
      reply('用法：/biliuser 2，或 /up主 2；也可用 /bili视频 BV号 查公开视频信息。');
      return;
    }
    const mid = midOf(input);
    if (mid === '') {
      reply('没有识别到 UID 或 BV 号。用法：/biliuser 2，或 /bili视频 BV1GJ411x7h7。');
      return;
    }
    await replyUserCard(ctx, mid);
  },
};

export default bilibiliFeature;
