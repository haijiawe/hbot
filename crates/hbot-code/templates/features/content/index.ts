// 内容创作与排期：选题池、稿件、排期、发布清单和数据复盘。
//
// 只做会话内内容台账：不自动登录平台、不自动发帖、不抓平台播放量。排期与发布
// 需要配置在 `content.managers` 里的运营 ID；写稿和提选题对团队开放。所有数据
// 只写本地 KV，TTL 不超过宿主 30 天上限。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_ITEMS = 200;
const MAX_TITLE_CHARS = 120;
const MAX_BODY_CHARS = 4000;
const MAX_CHANNEL_CHARS = 40;
const MAX_LINK_CHARS = 300;

type Stage = 'idea' | 'draft' | 'ready' | 'published';

interface Metrics {
  views: number;
  interactions: number;
}

interface ContentItem {
  id: string;
  title: string;
  channel: string;
  stage: Stage;
  body: string;
  scheduledAt?: string;
  publishedAt?: number;
  link?: string;
  metrics?: Metrics;
  createdAt: number;
  updatedAt: number;
}

const STAGES: Array<{ stage: Stage; label: string }> = [
  { stage: 'idea', label: '选题' },
  { stage: 'draft', label: '草稿' },
  { stage: 'ready', label: '待发布' },
  { stage: 'published', label: '已发布' },
];

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function itemsOf(value: unknown): ContentItem[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is ContentItem => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<ContentItem>;
    return (
      typeof item.id === 'string' &&
      typeof item.title === 'string' &&
      typeof item.channel === 'string' &&
      (item.stage === 'idea' ||
        item.stage === 'draft' ||
        item.stage === 'ready' ||
        item.stage === 'published') &&
      typeof item.body === 'string' &&
      typeof item.createdAt === 'number' &&
      typeof item.updatedAt === 'number'
    );
  });
}

function contentId(now: number): string {
  return 'C' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function stageLabel(stage: Stage): string {
  const found = STAGES.find((row) => row.stage === stage);
  return found === undefined ? stage : found.label;
}

function splitFields(args: string): string[] {
  return args.replace(/｜/g, '|').split('|').map((part) => part.trim());
}

function scheduleValid(value: string): boolean {
  const matched = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2})$/.exec(value);
  if (matched === null) return false;
  const year = Number(matched[1]);
  const month = Number(matched[2]);
  const day = Number(matched[3]);
  const hour = Number(matched[4]);
  const minute = Number(matched[5]);
  const date = new Date(Date.UTC(year, month - 1, day, hour, minute));
  return (
    date.getUTCFullYear() === year &&
    date.getUTCMonth() === month - 1 &&
    date.getUTCDate() === day &&
    date.getUTCHours() === hour &&
    date.getUTCMinutes() === minute
  );
}

function findItem(items: ContentItem[], id: string): ContentItem | undefined {
  const wanted = id.trim().toUpperCase();
  return items.find((item) => item.id.toUpperCase() === wanted);
}

function itemLine(item: ContentItem): string {
  const schedule = item.scheduledAt === undefined ? '' : '｜' + item.scheduledAt;
  return '  ' + item.id + ' [' + stageLabel(item.stage) + '] ' + item.title + '（' + item.channel + '）' + schedule;
}

export const contentFeature: FeatureModule = {
  id: 'content',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = 'content:items:' + ctx.conversationId;
    const items = itemsOf(await ctx.kv.get(key));
    const managers = managersOf(ctx.feature.config('content'));
    const manager = managers.includes(ctx.senderId);

    async function save(next: ContentItem[]): Promise<void> {
      await ctx.kv.set(key, next.slice(-MAX_ITEMS), { ttlMs: TTL_MS });
    }

    if (name === '选题') {
      const parts = splitFields(args);
      const title = (parts[0] ?? '').slice(0, MAX_TITLE_CHARS);
      if (title.length === 0) {
        reply('用法：/选题 <标题>|<渠道>。渠道可省略，默认「通用」。');
        return;
      }
      if (items.length >= MAX_ITEMS) {
        reply('内容已到 ' + MAX_ITEMS + ' 条上限，先 /删除内容 <ID> 清理。');
        return;
      }
      const item: ContentItem = {
        id: contentId(ctx.receivedAt),
        title,
        channel: (parts[1] ?? '通用').slice(0, MAX_CHANNEL_CHARS) || '通用',
        stage: 'idea',
        body: '',
        createdAt: ctx.receivedAt,
        updatedAt: ctx.receivedAt,
      };
      items.push(item);
      await save(items);
      reply('已创建选题 ' + item.id + '：' + item.title + '（' + item.channel + '）。发 /写稿 ' + item.id + '|<正文>。');
      return;
    }

    if (name === '选题列表') {
      if (items.length === 0) {
        reply('还没有选题。发 /选题 <标题>|<渠道> 建第一条。');
        return;
      }
      const lines = items.slice(-15).reverse().map(itemLine);
      reply('选题/内容（最近 ' + Math.min(items.length, 15) + ' 条）：\n' + lines.join('\n'));
      return;
    }

    if (name === '写稿') {
      const normalized = args.replace(/｜/g, '|');
      const separator = normalized.indexOf('|');
      if (separator <= 0) {
        reply('用法：/写稿 <ID>|<正文>。先发 /选题列表 看 ID。');
        return;
      }
      const item = findItem(items, normalized.slice(0, separator));
      if (item === undefined) {
        reply('没有找到这个内容 ID。');
        return;
      }
      const body = normalized.slice(separator + 1).trim().slice(0, MAX_BODY_CHARS);
      if (body.length === 0) {
        reply('正文不能为空。用法：/写稿 <ID>|<正文>。');
        return;
      }
      item.body = body;
      if (item.stage === 'idea') item.stage = 'draft';
      item.updatedAt = ctx.receivedAt;
      await save(items);
      reply('已写入 ' + item.id + ' 的稿件，共 ' + body.length + ' 字。发 /排期 ' + item.id + '|<YYYY-MM-DD HH:mm>。');
      return;
    }

    if (name === '排期') {
      if (!manager) {
        reply('只有配置在 content.managers 里的运营可以排期。');
        return;
      }
      const parts = splitFields(args);
      const item = findItem(items, parts[0] ?? '');
      if (item === undefined) {
        reply('没有找到这个内容 ID。');
        return;
      }
      const when = parts[1] ?? '';
      if (!scheduleValid(when)) {
        reply('排期时间格式应为 YYYY-MM-DD HH:mm，例如 2026-12-05 20:00。');
        return;
      }
      item.scheduledAt = when;
      if (item.stage === 'idea' || item.stage === 'draft') item.stage = 'ready';
      item.updatedAt = ctx.receivedAt;
      await save(items);
      reply('已排期 ' + item.id + '：' + when + '。');
      return;
    }

    if (name === '内容日历') {
      const scheduled = items
        .filter((item) => item.scheduledAt !== undefined)
        .sort((left, right) => (left.scheduledAt ?? '').localeCompare(right.scheduledAt ?? ''));
      if (scheduled.length === 0) {
        reply('还没有排期内容。发 /排期 <ID>|<YYYY-MM-DD HH:mm> 添加。');
        return;
      }
      const lines = scheduled
        .slice(0, 30)
        .map((item) => '  ' + (item.scheduledAt ?? '') + '｜' + item.title + '｜' + stageLabel(item.stage));
      reply('内容日历：\n' + lines.join('\n'));
      return;
    }

    if (name === '发布清单') {
      const ready = items.filter((item) => item.stage === 'ready');
      if (ready.length === 0) {
        reply('当前没有待发布内容。先 /写稿 和 /排期。');
        return;
      }
      const lines = ready.slice(-20).map(
        (item) =>
          '  ' +
          item.id +
          ' ' +
          item.title +
          '（' +
          item.channel +
          '）' +
          (item.scheduledAt === undefined ? '' : '｜' + item.scheduledAt),
      );
      reply('待发布 ' + ready.length + ' 条：\n' + lines.join('\n') + '\n发 /标记发布 <ID>|<链接>。');
      return;
    }

    if (name === '标记发布') {
      if (!manager) {
        reply('只有配置在 content.managers 里的运营可以标记发布。');
        return;
      }
      const parts = splitFields(args);
      const item = findItem(items, parts[0] ?? '');
      if (item === undefined) {
        reply('没有找到这个内容 ID。');
        return;
      }
      if (item.stage === 'published') {
        reply('这条内容已经标记为发布。');
        return;
      }
      item.stage = 'published';
      item.publishedAt = ctx.receivedAt;
      item.link = (parts[1] ?? '').slice(0, MAX_LINK_CHARS);
      item.updatedAt = ctx.receivedAt;
      await save(items);
      reply(
        '已标记发布 ' + item.id + '：' + item.title + '。' +
          (item.link.length > 0 ? '链接：' + item.link : '没有填链接，可在复盘时补数据。'),
      );
      return;
    }

    if (name === '内容复盘') {
      if (!manager) {
        reply('只有配置在 content.managers 里的运营可以写复盘数据。');
        return;
      }
      const parts = splitFields(args);
      const item = findItem(items, parts[0] ?? '');
      if (item === undefined) {
        reply('没有找到这个内容 ID。');
        return;
      }
      if (item.stage !== 'published') {
        reply('先 /标记发布 ' + item.id + '，再写复盘数据。');
        return;
      }
      const views = Number(parts[1] ?? '');
      const interactions = Number(parts[2] ?? '');
      if (
        !Number.isFinite(views) ||
        views < 0 ||
        !Number.isFinite(interactions) ||
        interactions < 0
      ) {
        reply('用法：/内容复盘 <ID>|<阅读/播放数>|<互动数>，两个数都必须是非负数字。');
        return;
      }
      item.metrics = {
        views: Math.floor(views),
        interactions: Math.floor(interactions),
      };
      item.updatedAt = ctx.receivedAt;
      await save(items);
      const rate = views === 0 ? 0 : (interactions / views) * 100;
      reply(
        '已记录 ' +
          item.id +
          '：播放/阅读 ' +
          item.metrics.views +
          '，互动 ' +
          item.metrics.interactions +
          '，互动率 ' +
          rate.toFixed(1) +
          '%。',
      );
      return;
    }

    if (name === '内容统计') {
      if (items.length === 0) {
        reply('还没有内容数据。先 /选题。');
        return;
      }
      const counts = STAGES.map((row) => {
        const count = items.filter((item) => item.stage === row.stage).length;
        return row.label + ' ' + count;
      });
      let views = 0;
      let interactions = 0;
      let topTitle = '';
      let topInteractions = -1;
      for (const item of items) {
        if (item.metrics === undefined) continue;
        views += item.metrics.views;
        interactions += item.metrics.interactions;
        if (item.metrics.interactions > topInteractions) {
          topInteractions = item.metrics.interactions;
          topTitle = item.title;
        }
      }
      const rate = views === 0 ? 0 : (interactions / views) * 100;
      reply(
        '内容统计：\n' +
          counts.join('｜') +
          '\n已填复盘 ' +
          items.filter((item) => item.metrics !== undefined).length +
          ' 条；累计播放/阅读 ' +
          views +
          '，互动 ' +
          interactions +
          '，互动率 ' +
          rate.toFixed(1) +
          '%。' +
          (topTitle.length > 0 ? '\n互动最高：' + topTitle + '（' + topInteractions + '）' : ''),
      );
      return;
    }

    if (name === '删除内容') {
      if (!manager) {
        reply('只有配置在 content.managers 里的运营可以删除内容。');
        return;
      }
      const id = args.split(/\s+/)[0] ?? '';
      const index = items.findIndex((item) => item.id.toUpperCase() === id.toUpperCase());
      if (index < 0) {
        reply('没有找到这个内容 ID。');
        return;
      }
      const [removed] = items.splice(index, 1);
      await save(items);
      reply('已删除 ' + (removed?.id ?? id) + '。');
      return;
    }
  },
};

export default contentFeature;
