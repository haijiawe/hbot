// 空间动态：QQ 空间没有稳定公开 API，且私有接口需要登录 Cookie。
//
// 这里只做“可配置的动态源”：feedUrl 由用户提供（自建镜像、RSSHub 私有部署或
// 其他合规导出），本包负责取回并按 JSON / RSS 两种形状解析。没有配置就明确说
// 未配置，不伪造一条空间动态。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

type Config = { feedUrl: string; cookie: string };

type JsonItem = {
  text?: string;
  content?: string;
  title?: string;
  link?: string;
  url?: string;
  created_at?: string;
  time?: string;
};

function configOf(ctx: MessageCtx): Config {
  const raw = ctx.feature.config('qzone');
  if (raw === null || typeof raw !== 'object') return { feedUrl: '', cookie: '' };
  const record = raw as { feedUrl?: unknown; cookie?: unknown };
  return {
    feedUrl: typeof record.feedUrl === 'string' ? record.feedUrl.trim().slice(0, 512) : '',
    cookie: typeof record.cookie === 'string' ? record.cookie.trim().slice(0, 4096) : '',
  };
}

function fromJson(body: string): string[] {
  const parsed = JSON.parse(body) as unknown;
  const items = Array.isArray(parsed)
    ? parsed
    : Array.isArray((parsed as { items?: unknown }).items)
      ? ((parsed as { items: unknown[] }).items)
      : [];
  return items.slice(0, 3).map((raw) => {
    const item = raw as JsonItem;
    const text = (item.text || item.content || item.title || '').replace(/\s+/g, ' ').trim();
    const link = item.link || item.url || '';
    const time = item.created_at || item.time || '';
    return (
      (time !== '' ? time + ' ' : '') +
      (text !== '' ? text.slice(0, 300) : '（无文字）') +
      (link !== '' ? '\n' + link : '')
    );
  });
}

function fromRss(body: string): string[] {
  const items = body.match(/<item\b[\s\S]*?<\/item>/gi) ?? [];
  return items.slice(0, 3).map((block) => {
    const title = (block.match(/<title>([\s\S]*?)<\/title>/i)?.[1] ?? '')
      .replace(/<!\[CDATA\[|\]\]>/g, '')
      .trim();
    const link = (block.match(/<link>([\s\S]*?)<\/link>/i)?.[1] ?? '').trim();
    const description = (block.match(/<description>([\s\S]*?)<\/description>/i)?.[1] ?? '')
      .replace(/<[^>]*>/g, '')
      .replace(/<!\[CDATA\[|\]\]>/g, '')
      .replace(/\s+/g, ' ')
      .trim();
    return title + (description !== '' ? '\n' + description.slice(0, 300) : '') +
      (link !== '' ? '\n' + link : '');
  });
}

export const qzoneFeature: FeatureModule = {
  id: 'qzone',
  async onMessage(ctx: MessageCtx) {
    const config = configOf(ctx);
    if (!/^https?:\/\//i.test(config.feedUrl)) {
      reply('未配置空间动态源：在功能配置 qzone 里填 feedUrl（JSON 或 RSS），可选 cookie。');
      return;
    }

    let body: string;
    try {
      const headers: Record<string, string> = { Accept: 'application/json, application/rss+xml, text/xml' };
      if (config.cookie !== '') headers.Cookie = config.cookie;
      const response = await ctx.http.get(config.feedUrl, {
        timeoutMs: 15000,
        maxBytes: 1024 * 1024,
        headers,
      });
      if (response.status !== 200) {
        reply('动态源返回 HTTP ' + response.status + '，请检查 feedUrl 与 cookie。');
        return;
      }
      body = response.body;
    } catch (error) {
      ctx.log('qzone 请求失败：' + String(error));
      if (String(error).includes('HBOT_HTTP_DENIED')) {
        reply('空间动态需要 permissions.http 允许你配置的 feedUrl 域名。');
      } else {
        reply('动态源暂时不可用，请稍后再试。');
      }
      return;
    }

    let lines: string[];
    try {
      lines = body.trimStart().startsWith('<') ? fromRss(body) : fromJson(body);
    } catch (error) {
      ctx.log('qzone 解析失败：' + String(error));
      reply('动态源格式无法解析：需要 JSON 数组/items，或 RSS 的 item。');
      return;
    }
    if (lines.length === 0) {
      reply('动态源里没有条目。');
      return;
    }
    reply(lines.join('\n\n'));
  },
};

export default qzoneFeature;
