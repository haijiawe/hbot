// 订阅：演示「读取外部 RSS/Atom」的功能包。
//
// 默认关闭，因为打开后要同时满足：
// 1. `hbot.json` 的 `permissions.http` 允许目标站点；
// 2. 会话面板里把订阅功能打开（可配置默认 URL）。
//
// 只做一次性读取，不轮询、不推送；需要定时推送时用 `onSchedule` 另写一个包，
// 并把 URL 放在功能配置里。这里不解析完整 XML，只取标题与前三个条目，避免把
// 模板写成一个小型 XML 解析器。
import { reply, type FeatureModule } from 'hbot';

const MAX_URL_CHARS = 300;
const MAX_ITEMS = 3;

function urlOf(config: unknown, args: string): string {
  const fromArgs = args.trim();
  if (fromArgs !== '') return fromArgs;
  if (config !== null && typeof config === 'object') {
    const value = (config as { url?: unknown }).url;
    if (typeof value === 'string' && value.trim() !== '') return value.trim();
  }
  return '';
}

function textOf(raw: string): string {
  return raw
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/gi, '$1')
    .replace(/<[^>]+>/g, '')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&quot;/gi, '"')
    .replace(/&#39;/gi, "'")
    .replace(/&amp;/gi, '&')
    .replace(/\s+/g, ' ')
    .trim();
}

function titleOf(block: string): string {
  const match = block.match(/<title[^>]*>([\s\S]*?)<\/title>/i);
  return match === null ? '' : textOf(match[1] ?? '');
}

function linkOf(block: string): string {
  const plain = block.match(/<link[^>]*>([\s\S]*?)<\/link>/i);
  if (plain !== null) {
    const value = textOf(plain[1] ?? '');
    if (value !== '') return value;
  }
  const links = block.match(/<link\b[^>]*>/gi) ?? [];
  for (const tag of links) {
    const href = tag.match(/\bhref\s*=\s*["']([^"']+)["']/i);
    if (href === null) continue;
    const rel = tag.match(/\brel\s*=\s*["']([^"']+)["']/i);
    if (rel !== null && rel[1]?.toLowerCase() === 'self') continue;
    return textOf(href[1] ?? '');
  }
  return '';
}

interface FeedItem {
  title: string;
  link: string;
}

function itemsOf(body: string): FeedItem[] {
  const blocks = body.match(/<(?:item|entry)\b[\s\S]*?<\/(?:item|entry)>/gi) ?? [];
  const items: FeedItem[] = [];
  for (const block of blocks) {
    const title = titleOf(block);
    const link = linkOf(block);
    if (title === '' && link === '') continue;
    items.push({ title: title === '' ? '(无标题)' : title, link });
    if (items.length >= MAX_ITEMS) break;
  }
  return items;
}

export const rssFeature: FeatureModule = {
  id: 'rss',
  async onMessage(ctx) {
    const url = urlOf(ctx.feature.config('rss'), ctx.command?.args ?? '');
    if (url === '') {
      reply('用法：/订阅 https://example.com/feed.xml；也可以把默认 URL 写进功能配置。');
      return;
    }
    if (!/^https?:\/\//i.test(url)) {
      reply('只支持 http/https 地址。');
      return;
    }
    if (url.length > MAX_URL_CHARS) {
      reply('地址太长，最多 ' + String(MAX_URL_CHARS) + ' 个字符。');
      return;
    }

    try {
      const response = await ctx.http.get(url, {
        timeoutMs: 8000,
        headers: { Accept: 'application/rss+xml, application/atom+xml, application/xml, text/xml' },
      });
      if (response.status !== 200) {
        reply('订阅源返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const items = itemsOf(response.body);
      if (items.length === 0) {
        reply('没有解析到条目：确认地址是 RSS/Atom，且返回的是 XML 而不是网页。');
        return;
      }
      const lines = items.map((item, index) => {
        const suffix = item.link === '' ? '' : '\n' + item.link;
        return index + 1 + '. ' + item.title + suffix;
      });
      reply('最新 ' + String(items.length) + ' 条：\n' + lines.join('\n'));
    } catch (error) {
      ctx.log('订阅读取失败：' + String(error));
      reply(
        '订阅读取失败：检查 hbot.json 的 permissions.http 是否允许这个站点，' +
          '以及本会话是否已打开订阅功能。',
      );
    }
  },
};

export default rssFeature;
