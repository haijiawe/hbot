// 预约与排班：创建时段、预约、我的预约、取消和查看占用。
//
// 只做会话内台账，不对接日历/会议室/挂号系统；默认带 3 个演示时段，
// 每个时段有独立名额。`排班` 只有 `booking.managers` 里的平台 ID 能执行。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_SLOTS = 30;
const MAX_CAPACITY = 50;
const MAX_LABEL = 80;

interface Slot {
  id: string;
  label: string;
  capacity: number;
  members: string[];
  at: number;
}

const DEFAULT_SLOTS: Slot[] = [
  { id: 'S1', label: '09:00–10:00', capacity: 3, members: [], at: 0 },
  { id: 'S2', label: '14:00–15:00', capacity: 3, members: [], at: 0 },
  { id: 'S3', label: '16:00–17:00', capacity: 3, members: [], at: 0 },
];

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function slotsOf(value: unknown): Slot[] | null {
  if (value === null || value === undefined) return null;
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Slot => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Slot>;
    return (
      typeof item.id === 'string' &&
      typeof item.label === 'string' &&
      item.label.trim().length > 0 &&
      typeof item.capacity === 'number' &&
      Number.isInteger(item.capacity) &&
      item.capacity >= 1 &&
      item.capacity <= MAX_CAPACITY &&
      Array.isArray(item.members) &&
      item.members.every((member) => typeof member === 'string') &&
      typeof item.at === 'number'
    );
  });
}

function currentSlots(value: unknown): Slot[] {
  return slotsOf(value) ?? DEFAULT_SLOTS.map((slot) => ({ ...slot, members: [...slot.members] }));
}

function slotId(now: number): string {
  return 'S' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 4).toUpperCase();
}

function slotLine(slot: Slot): string {
  return '  ' + slot.id + ' ' + slot.label + '｜' + slot.members.length + '/' + slot.capacity;
}

export const bookingFeature: FeatureModule = {
  id: 'booking',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = 'booking:slots:' + ctx.conversationId;
    const slots = currentSlots(await ctx.kv.get(key));

    async function save(next: Slot[]): Promise<void> {
      await ctx.kv.set(key, next.slice(-MAX_SLOTS), { ttlMs: TTL_MS });
    }

    if (name === '预约列表') {
      if (slots.length === 0) {
        reply('还没有可预约时段。管理员发 /排班 <时间>|<名额> 建一个。');
        return;
      }
      reply('可预约时段：\n' + slots.map(slotLine).join('\n') + '\n发 /预约 <时段ID>。');
      return;
    }

    if (name === '预约') {
      const id = args.split(/\s+/)[0] ?? '';
      const slot = slots.find((item) => item.id === id);
      if (slot === undefined) {
        reply('没有这个时段。发 /预约列表 看可预约时段。');
        return;
      }
      if (slot.members.includes(ctx.senderId)) {
        reply('你已经预约过 ' + slot.id + ' 了。');
        return;
      }
      if (slot.members.length >= slot.capacity) {
        reply('这个时段已经满了，换一个时段试试。');
        return;
      }
      slot.members.push(ctx.senderId);
      await save(slots);
      reply('预约成功：' + slot.id + ' ' + slot.label + '。发 /我的预约 查看，/取消预约 ' + slot.id + ' 取消。');
      return;
    }

    if (name === '我的预约') {
      const mine = slots.filter((slot) => slot.members.includes(ctx.senderId));
      if (mine.length === 0) {
        reply('你还没有预约。发 /预约列表 看可预约时段。');
        return;
      }
      reply('你的预约：\n' + mine.map(slotLine).join('\n'));
      return;
    }

    if (name === '取消预约') {
      const id = args.split(/\s+/)[0] ?? '';
      const slot = slots.find((item) => item.id === id);
      if (slot === undefined) {
        reply('没有这个时段。发 /我的预约 查看自己的预约。');
        return;
      }
      if (!slot.members.includes(ctx.senderId)) {
        reply('你没有预约过 ' + slot.id + '。');
        return;
      }
      slot.members = slot.members.filter((member) => member !== ctx.senderId);
      await save(slots);
      reply('已取消预约 ' + slot.id + ' ' + slot.label + '。');
      return;
    }

    if (name === '排班') {
      if (!managersOf(ctx.feature.config('booking')).includes(ctx.senderId)) {
        reply('只有配置在 booking.managers 里的排班管理员可以创建时段。');
        return;
      }
      const separator = args.includes('|') ? '|' : args.includes('｜') ? '｜' : '';
      if (separator.length === 0) {
        reply('用法：/排班 <时间/名称>|<名额>。');
        return;
      }
      const [labelRaw, capacityRaw] = args.split(separator);
      const label = (labelRaw ?? '').trim().slice(0, MAX_LABEL);
      const capacity = Number((capacityRaw ?? '').trim());
      if (label.length === 0 || !Number.isInteger(capacity) || capacity < 1 || capacity > MAX_CAPACITY) {
        reply('时段名称不能为空，名额必须是 1–' + MAX_CAPACITY + ' 的整数。');
        return;
      }
      if (slots.length >= MAX_SLOTS) {
        reply('时段已到 ' + MAX_SLOTS + ' 个上限，请先清理旧时段。');
        return;
      }
      const slot: Slot = {
        id: slotId(ctx.receivedAt),
        label,
        capacity,
        members: [],
        at: ctx.receivedAt,
      };
      slots.push(slot);
      await save(slots);
      reply('已创建时段 ' + slot.id + '：' + slot.label + '，名额 ' + slot.capacity + '。');
    }
    if (name === '删除时段') {
      if (!managersOf(ctx.feature.config('booking')).includes(ctx.senderId)) {
        reply('只有配置在 booking.managers 里的排班管理员可以删除时段。');
        return;
      }
      const id = args.split(/\s+/)[0] ?? '';
      const index = slots.findIndex((item) => item.id === id);
      if (index < 0) {
        reply('没有这个时段。发 /预约列表 看现有时间段。');
        return;
      }
      const [removed] = slots.splice(index, 1);
      await save(slots);
      reply('已删除时段 ' + (removed?.id ?? '') + ' ' + (removed?.label ?? '') + '。');
    }
  },
};

export default bookingFeature;
