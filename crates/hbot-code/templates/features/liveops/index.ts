// 直播运营与场控：开播、讲解清单、弹幕抽奖、场控词、直播数据与复盘。
//
// 只做会话内场控：宿主没有直播平台事件时，用普通消息模拟弹幕参与抽奖和场控
// 关键词回复；不接直播间 API、不自动上架商品、不伪造观看人数。开播/讲解/抽奖/
// 数据/下播/场控配置只允许 `liveops.managers`，看板与复盘对团队开放。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_SEGMENTS = 30;
const MAX_CONTROLS = 100;
const MAX_ENTRANTS = 500;
const MAX_TEXT_CHARS = 300;
const MAX_NAME_CHARS = 80;

type SessionStatus = 'live' | 'ended';
type GiveawayStatus = 'open' | 'drawn';

interface Segment {
  title: string;
  sellingPoint: string;
  at: number;
}

interface LiveStats {
  views: number;
  peak: number;
  interactions: number;
}

interface Giveaway {
  keyword: string;
  quota: number;
  entrants: string[];
  winners: string[];
  status: GiveawayStatus;
}

interface LiveSession {
  id: string;
  title: string;
  platform: string;
  status: SessionStatus;
  startedAt: number;
  endedAt?: number;
  segments: Segment[];
  stats: LiveStats;
  giveaway?: Giveaway;
}

interface ControlRule {
  keyword: string;
  reply: string;
}

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function sessionOf(value: unknown): LiveSession | null {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return null;
  const raw = value as Partial<LiveSession>;
  if (
    typeof raw.id !== 'string' ||
    typeof raw.title !== 'string' ||
    typeof raw.platform !== 'string' ||
    (raw.status !== 'live' && raw.status !== 'ended') ||
    typeof raw.startedAt !== 'number'
  ) {
    return null;
  }

  const segments: Segment[] = [];
  if (Array.isArray(raw.segments)) {
    for (const row of raw.segments) {
      if (row === null || typeof row !== 'object') continue;
      const segment = row as Partial<Segment>;
      if (
        typeof segment.title === 'string' &&
        typeof segment.sellingPoint === 'string' &&
        typeof segment.at === 'number'
      ) {
        segments.push({ title: segment.title, sellingPoint: segment.sellingPoint, at: segment.at });
      }
    }
  }

  const rawStats = raw.stats;
  const stats: LiveStats =
    rawStats !== null && typeof rawStats === 'object'
      ? {
          views: numberOrZero((rawStats as Partial<LiveStats>).views),
          peak: numberOrZero((rawStats as Partial<LiveStats>).peak),
          interactions: numberOrZero((rawStats as Partial<LiveStats>).interactions),
        }
      : { views: 0, peak: 0, interactions: 0 };

  let giveaway: Giveaway | undefined;
  if (raw.giveaway !== null && typeof raw.giveaway === 'object') {
    const rawGiveaway = raw.giveaway as Partial<Giveaway>;
    if (
      typeof rawGiveaway.keyword === 'string' &&
      typeof rawGiveaway.quota === 'number' &&
      (rawGiveaway.status === 'open' || rawGiveaway.status === 'drawn')
    ) {
      giveaway = {
        keyword: rawGiveaway.keyword,
        quota: rawGiveaway.quota,
        entrants: stringArrayOf(rawGiveaway.entrants),
        winners: stringArrayOf(rawGiveaway.winners),
        status: rawGiveaway.status,
      };
    }
  }

  return {
    id: raw.id,
    title: raw.title,
    platform: raw.platform,
    status: raw.status,
    startedAt: raw.startedAt,
    endedAt: typeof raw.endedAt === 'number' ? raw.endedAt : undefined,
    segments: segments.slice(-MAX_SEGMENTS),
    stats,
    giveaway,
  };
}

function numberOrZero(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) && value >= 0 ? value : 0;
}

function stringArrayOf(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  return value.filter((item): item is string => typeof item === 'string' && item.trim().length > 0);
}

function controlsOf(value: unknown): ControlRule[] {
  if (!Array.isArray(value)) return [];
  const rows: ControlRule[] = [];
  for (const raw of value) {
    if (raw === null || typeof raw !== 'object') continue;
    const item = raw as Partial<ControlRule>;
    if (typeof item.keyword === 'string' && typeof item.reply === 'string') {
      rows.push({ keyword: item.keyword, reply: item.reply });
    }
  }
  return rows;
}

function splitFields(args: string): string[] {
  return args.replace(/｜/g, '|').split('|').map((part) => part.trim());
}

function liveId(now: number): string {
  return 'L' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function maskUser(id: string): string {
  if (id.length <= 4) return '用户' + id;
  return id.slice(0, 2) + '***' + id.slice(-2);
}

function durationMinutes(session: LiveSession, now: number): string {
  const end = session.endedAt ?? now;
  const minutes = Math.floor(Math.max(0, end - session.startedAt) / 60000);
  return minutes < 1 ? '不足 1 分钟' : minutes + ' 分钟';
}

function statsLine(session: LiveSession): string {
  return (
    '观看 ' +
    session.stats.views +
    '｜峰值 ' +
    session.stats.peak +
    '｜互动 ' +
    session.stats.interactions
  );
}

export const liveopsFeature: FeatureModule = {
  id: 'liveops',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const sessionKey = 'live:session:' + ctx.conversationId;
    const controlsKey = 'live:controls:' + ctx.conversationId;

    async function saveSession(session: LiveSession): Promise<void> {
      await ctx.kv.set(sessionKey, session, { ttlMs: TTL_MS });
    }

    async function saveControls(controls: ControlRule[]): Promise<void> {
      await ctx.kv.set(controlsKey, controls.slice(0, MAX_CONTROLS), { ttlMs: TTL_MS });
    }

    if (name === '') {
      const session = sessionOf(await ctx.kv.get(sessionKey));
      if (session === null || session.status !== 'live') return;
      const text = (ctx.text ?? '').trim();
      if (text.length === 0) return;

      const giveaway = session.giveaway;
      if (giveaway !== undefined && giveaway.status === 'open' && text.includes(giveaway.keyword)) {
        if (giveaway.entrants.includes(ctx.senderId)) return;
        if (giveaway.entrants.length >= MAX_ENTRANTS) {
          reply('抽奖参与人数已满 ' + MAX_ENTRANTS + '，等运营开奖。');
          return;
        }
        giveaway.entrants.push(ctx.senderId);
        await saveSession(session);
        reply('已记录抽奖参与：' + maskUser(ctx.senderId) + '。开奖由运营发 /抽奖开奖。');
        return;
      }

      const controls = controlsOf(await ctx.kv.get(controlsKey));
      const rule = controls.find((item) => text.includes(item.keyword));
      if (rule !== undefined) reply(rule.reply);
      return;
    }

    const managers = managersOf(ctx.feature.config('liveops'));
    const manager = managers.includes(ctx.senderId);
    let session = sessionOf(await ctx.kv.get(sessionKey));

    if (name === '开播') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以开播。');
        return;
      }
      if (session !== null && session.status === 'live') {
        reply('已经在直播中：' + session.title + '。先 /下播 再开新场。');
        return;
      }
      const parts = splitFields(args);
      const title = (parts[0] ?? '').slice(0, MAX_NAME_CHARS);
      if (title.length === 0) {
        reply('用法：/开播 <标题>|<平台>。');
        return;
      }
      session = {
        id: liveId(ctx.receivedAt),
        title,
        platform: (parts[1] ?? '通用').slice(0, 40) || '通用',
        status: 'live',
        startedAt: ctx.receivedAt,
        segments: [],
        stats: { views: 0, peak: 0, interactions: 0 },
      };
      await saveSession(session);
      reply(
        '已开播 ' +
          session.id +
          '：' +
          session.title +
          '（' +
          session.platform +
          '）。发 /上讲解、/弹幕抽奖、/场控 开始场控。',
      );
      return;
    }

    if (name === '直播看板') {
      if (session === null) {
        reply('还没有开播记录。运营发 /开播 <标题>|<平台>。');
        return;
      }
      const giveaway =
        session.giveaway === undefined
          ? '无'
          : session.giveaway.status === 'open'
            ? '进行中「' + session.giveaway.keyword + '」' + session.giveaway.entrants.length + ' 人'
            : '已开奖「' + session.giveaway.keyword + '」' + session.giveaway.winners.length + ' 人';
      reply(
        '直播看板：\n' +
          (session.status === 'live' ? '直播中' : '已下播') +
          '｜' +
          session.title +
          '｜' +
          session.platform +
          '\n时长 ' +
          durationMinutes(session, ctx.receivedAt) +
          '｜讲解 ' +
          session.segments.length +
          ' 段｜抽奖 ' +
          giveaway +
          '\n' +
          statsLine(session),
      );
      return;
    }

    if (name === '上讲解') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以上讲解。');
        return;
      }
      if (session === null || session.status !== 'live') {
        reply('还没有直播中的场次。先 /开播。');
        return;
      }
      const parts = splitFields(args);
      const title = (parts[0] ?? '').slice(0, MAX_NAME_CHARS);
      if (title.length === 0) {
        reply('用法：/上讲解 <主题/商品>|<卖点>。');
        return;
      }
      if (session.segments.length >= MAX_SEGMENTS) {
        reply('讲解已到 ' + MAX_SEGMENTS + ' 段上限，先 /删除讲解 <序号>。');
        return;
      }
      session.segments.push({
        title,
        sellingPoint: (parts[1] ?? '未填写卖点').slice(0, MAX_TEXT_CHARS) || '未填写卖点',
        at: ctx.receivedAt,
      });
      await saveSession(session);
      reply('已上讲解 ' + session.segments.length + '：' + title + '。');
      return;
    }

    if (name === '讲解清单') {
      if (session === null) {
        reply('还没有直播记录。');
        return;
      }
      if (session.segments.length === 0) {
        reply('这场还没有讲解。运营发 /上讲解 <主题>|<卖点>。');
        return;
      }
      const lines = session.segments.map(
        (segment, index) => '  ' + (index + 1) + '. ' + segment.title + '｜' + segment.sellingPoint,
      );
      reply('讲解清单（' + session.segments.length + ' 段）：\n' + lines.join('\n'));
      return;
    }

    if (name === '删除讲解') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以删除讲解。');
        return;
      }
      if (session === null || session.status !== 'live') {
        reply('还没有直播中的场次。');
        return;
      }
      const index = Number(args.split(/\s+/)[0] ?? '');
      if (!Number.isInteger(index) || index < 1 || index > session.segments.length) {
        reply('用法：/删除讲解 <序号>。先发 /讲解清单 看序号。');
        return;
      }
      const [removed] = session.segments.splice(index - 1, 1);
      await saveSession(session);
      reply('已删除讲解 ' + index + '：' + (removed?.title ?? '') + '。');
      return;
    }

    if (name === '弹幕抽奖') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以发起抽奖。');
        return;
      }
      if (session === null || session.status !== 'live') {
        reply('还没有直播中的场次。先 /开播。');
        return;
      }
      const parts = splitFields(args);
      const keyword = (parts[0] ?? '').slice(0, 20);
      const quota = Number(parts[1] ?? '');
      if (keyword.length === 0 || !Number.isInteger(quota) || quota < 1 || quota > 50) {
        reply('用法：/弹幕抽奖 <关键词>|<名额 1-50>。');
        return;
      }
      session.giveaway = {
        keyword,
        quota,
        entrants: [],
        winners: [],
        status: 'open',
      };
      await saveSession(session);
      reply('已发起弹幕抽奖：发送含「' + keyword + '」的消息参与，名额 ' + quota + '。运营发 /抽奖开奖。');
      return;
    }

    if (name === '抽奖开奖') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以开奖。');
        return;
      }
      if (session === null || session.giveaway === undefined) {
        reply('当前没有抽奖。先 /弹幕抽奖 <关键词>|<名额>。');
        return;
      }
      const giveaway = session.giveaway;
      if (giveaway.status === 'drawn') {
        reply('这次抽奖已经开过：' + giveaway.winners.map(maskUser).join('、') + '。');
        return;
      }
      if (giveaway.entrants.length === 0) {
        reply('还没有人参与「' + giveaway.keyword + '」，先让大家发关键词。');
        return;
      }
      const pool = [...giveaway.entrants];
      const winners: string[] = [];
      while (winners.length < giveaway.quota && pool.length > 0) {
        const index = Math.floor(Math.random() * pool.length);
        const [picked] = pool.splice(index, 1);
        if (picked !== undefined) winners.push(picked);
      }
      giveaway.winners = winners;
      giveaway.status = 'drawn';
      await saveSession(session);
      reply(
        '抽奖开奖「' +
          giveaway.keyword +
          '」：' +
          winners.map(maskUser).join('、') +
          '。共 ' +
          giveaway.entrants.length +
          ' 人参与。',
      );
      return;
    }

    if (name === '直播数据') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以写直播数据。');
        return;
      }
      if (session === null || session.status !== 'live') {
        reply('还没有直播中的场次。');
        return;
      }
      const parts = splitFields(args);
      const views = Number(parts[0] ?? '');
      const peak = Number(parts[1] ?? '');
      const interactions = Number(parts[2] ?? '');
      if (
        !Number.isInteger(views) ||
        views < 0 ||
        !Number.isInteger(peak) ||
        peak < 0 ||
        !Number.isInteger(interactions) ||
        interactions < 0
      ) {
        reply('用法：/直播数据 <观看数>|<峰值>|<互动数>，三个数都必须是非负整数。');
        return;
      }
      session.stats = { views, peak, interactions };
      await saveSession(session);
      reply('已更新直播数据：' + statsLine(session) + '。');
      return;
    }

    if (name === '下播') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以下播。');
        return;
      }
      if (session === null || session.status !== 'live') {
        reply('当前没有直播中的场次。');
        return;
      }
      session.status = 'ended';
      session.endedAt = ctx.receivedAt;
      await saveSession(session);
      reply(
        '已下播：' +
          session.title +
          '，时长 ' +
          durationMinutes(session, ctx.receivedAt) +
          '，讲解 ' +
          session.segments.length +
          ' 段。发 /直播复盘 看汇总。',
      );
      return;
    }

    if (name === '直播复盘') {
      if (session === null) {
        reply('还没有直播记录。');
        return;
      }
      if (session.status === 'live') {
        reply('直播还在进行中，先 /下播 再看复盘。');
        return;
      }
      const giveaway =
        session.giveaway === undefined
          ? '没有抽奖'
          : '抽奖「' +
            session.giveaway.keyword +
            '」' +
            session.giveaway.entrants.length +
            ' 人参与，开奖 ' +
            (session.giveaway.winners.length === 0
              ? '未开奖'
              : session.giveaway.winners.map(maskUser).join('、'));
      reply(
        '直播复盘：\n' +
          session.title +
          '｜' +
          session.platform +
          '\n时长 ' +
          durationMinutes(session, ctx.receivedAt) +
          '｜讲解 ' +
          session.segments.length +
          ' 段｜' +
          giveaway +
          '\n' +
          statsLine(session),
      );
      return;
    }

    if (name === '场控') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以配置场控词。');
        return;
      }
      const parts = splitFields(args);
      const keyword = (parts[0] ?? '').slice(0, 30);
      const text = (parts[1] ?? '').slice(0, MAX_TEXT_CHARS);
      if (keyword.length === 0 || text.length === 0) {
        reply('用法：/场控 <关键词>|<自动回复>。');
        return;
      }
      const controls = controlsOf(await ctx.kv.get(controlsKey));
      const existing = controls.find((item) => item.keyword === keyword);
      if (existing === undefined) {
        if (controls.length >= MAX_CONTROLS) {
          reply('场控词已到 ' + MAX_CONTROLS + ' 条上限，先 /删除场控 <关键词>。');
          return;
        }
        controls.push({ keyword, reply: text });
      } else {
        existing.reply = text;
      }
      await saveControls(controls);
      reply('已设置场控词「' + keyword + '」。');
      return;
    }

    if (name === '场控列表') {
      const controls = controlsOf(await ctx.kv.get(controlsKey));
      if (controls.length === 0) {
        reply('还没有场控词。运营发 /场控 <关键词>|<自动回复>。');
        return;
      }
      const lines = controls.map((item, index) => '  ' + (index + 1) + '. ' + item.keyword + ' → ' + item.reply);
      reply('场控词 ' + controls.length + ' 条：\n' + lines.join('\n'));
      return;
    }

    if (name === '删除场控') {
      if (!manager) {
        reply('只有配置在 liveops.managers 里的直播运营可以删除场控词。');
        return;
      }
      const keyword = args.split(/\s+/)[0] ?? '';
      const controls = controlsOf(await ctx.kv.get(controlsKey));
      const next = controls.filter((item) => item.keyword !== keyword);
      if (next.length === controls.length) {
        reply('没有找到场控词「' + keyword + '」。');
        return;
      }
      await saveControls(next);
      reply('已删除场控词「' + keyword + '」。');
      return;
    }
  },
};

export default liveopsFeature;
