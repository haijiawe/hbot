// 动漫截图搜番：把图片 URL 交给 trace.moe 公开接口，返回作品、集数、时间点和预览图。
//
// trace.moe 只接受公开可访问的图片 URL；OneBot 的图片段通常带 `url`，Telegram 只给
// `file_id`，所以没有 URL 时只能提示用户用 `/搜番 <图片直链>`。包本身不下载图片字节。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://api.trace.moe/search?anilistInfo&url=';
const MIN_SIMILARITY = 0.7;

type TraceTitle = {
  chinese?: string;
  native?: string;
  romaji?: string;
  english?: string;
};

type TraceAnilist = {
  title?: TraceTitle;
  isAdult?: boolean;
  siteUrl?: string;
};

type TraceResult = {
  anilist?: TraceAnilist;
  filename?: string;
  episode?: number | string;
  from?: number;
  similarity?: number;
  image?: string;
};

type TraceResponse = {
  error?: string;
  result?: TraceResult[];
};

function imageUrlOf(ctx: MessageCtx): string | undefined {
  const argument = (ctx.command?.args ?? '').trim();
  const first = argument.split(/\s+/, 1)[0] ?? '';
  if (/^https?:\/\//i.test(first)) return first;
  for (const attachment of ctx.attachments ?? []) {
    if (attachment.kind === 'image' && attachment.url) return attachment.url;
  }
  return undefined;
}

function titleOf(result: TraceResult): string {
  const title = result.anilist?.title;
  return (
    title?.chinese ||
    title?.native ||
    title?.romaji ||
    title?.english ||
    result.filename ||
    '未知作品'
  );
}

function episodeOf(result: TraceResult): string {
  if (typeof result.episode === 'number' && Number.isFinite(result.episode)) {
    return `第 ${result.episode} 集`;
  }
  if (typeof result.episode === 'string' && result.episode.trim().length > 0) {
    return `第 ${result.episode.trim()} 集`;
  }
  return '集数未知';
}

function timeOf(seconds: number | undefined): string {
  if (typeof seconds !== 'number' || !Number.isFinite(seconds) || seconds < 0) {
    return '时间未知';
  }
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const rest = total % 60;
  const mmss = `${String(minutes).padStart(2, '0')}:${String(rest).padStart(2, '0')}`;
  return hours > 0 ? `${hours}:${mmss}` : mmss;
}

function bestResult(response: TraceResponse): TraceResult | undefined {
  const results = response.result ?? [];
  return results.find((result) => {
    const similarity = result.similarity;
    return (
      result.anilist?.isAdult !== true &&
      typeof similarity === 'number' &&
      Number.isFinite(similarity) &&
      similarity >= MIN_SIMILARITY
    );
  });
}

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return message.includes('HBOT_HTTP_DENIED') || message.includes('permissions.http');
}

export const tracemoeFeature: FeatureModule = {
  id: 'tracemoe',
  async onMessage(ctx) {
    const explicit = ctx.command !== undefined;
    const url = imageUrlOf(ctx);

    if (!url) {
      if (explicit) {
        reply(
          '用法：/搜番 <图片直链>；也可以直接发图片。' +
            '当前平台没有给出可下载的图片 URL（例如 Telegram 只有 file_id）。',
        );
      }
      return;
    }

    let response: TraceResponse;
    try {
      const http = await ctx.http.get(ENDPOINT + encodeURIComponent(url), {
        timeoutMs: 20000,
      });
      if (http.status !== 200) {
        if (explicit) reply(`搜番服务返回 HTTP ${http.status}，请稍后再试。`);
        return;
      }
      response = JSON.parse(http.body) as TraceResponse;
    } catch (error) {
      if (isConfigurationError(error)) {
        ctx.log('tracemoe 被授权闸拒绝：' + String(error));
        if (explicit) {
          reply('搜番需要 permissions.http 允许 api.trace.moe。');
        }
        return;
      }
      ctx.log('tracemoe 请求失败：' + String(error));
      if (explicit) reply('搜番服务暂时不可用，请稍后再试。');
      return;
    }

    if (response.error) {
      ctx.log('tracemoe 返回错误：' + response.error);
      if (explicit) reply('没认出这张图：' + response.error);
      return;
    }

    const result = bestResult(response);
    if (!result) {
      if (explicit) reply(`没找到足够相似的动漫截图（阈值 ${MIN_SIMILARITY * 100}%）。`);
      return;
    }

    const similarity = Math.round((result.similarity ?? 0) * 100);
    reply(
      `《${titleOf(result)}》${episodeOf(result)} ${timeOf(result.from)}` +
        `（相似度 ${similarity}%）`,
    );

    if (result.image) {
      try {
        await ctx.sendImage(ctx.conversationId, result.image);
      } catch (error) {
        // 预览图不是主结果：发送失败只记日志，不把已经给出的文字撤掉。
        ctx.log('tracemoe 预览图发送失败：' + String(error));
      }
    }
  },
};

export default tracemoeFeature;
