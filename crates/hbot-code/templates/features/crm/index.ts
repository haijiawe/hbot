// CRM 与销售线索：客户、阶段、跟进记录、负责人、成交金额与漏斗。
//
// 只做会话内销售台账：不接外部 CRM、不自动发邮件、不承诺成交概率。新增客户
// 对团队开放；跟进、推进、成交和输单只允许负责人或 `crm.managers`；分配与删除
// 只允许管理员。所有数据写本地 KV，TTL 不超过宿主 30 天上限。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_CUSTOMERS = 200;
const MAX_NOTES = 50;
const MAX_NAME_CHARS = 60;
const MAX_TEXT_CHARS = 300;

type Stage = 'new' | 'contacted' | 'qualified' | 'proposal' | 'won' | 'lost';

interface Note {
  text: string;
  at: number;
  by: string;
}

interface Customer {
  id: string;
  name: string;
  source: string;
  need: string;
  stage: Stage;
  owner: string;
  amount: number;
  notes: Note[];
  createdAt: number;
  updatedAt: number;
}

const STAGES: Array<{ stage: Stage; label: string }> = [
  { stage: 'new', label: '新线索' },
  { stage: 'contacted', label: '已联系' },
  { stage: 'qualified', label: '已验证' },
  { stage: 'proposal', label: '方案中' },
  { stage: 'won', label: '已成交' },
  { stage: 'lost', label: '已输单' },
];

const STAGE_ALIASES: Record<string, Stage> = {
  new: 'new',
  新线索: 'new',
  新客户: 'new',
  contacted: 'contacted',
  已联系: 'contacted',
  qualified: 'qualified',
  已验证: 'qualified',
  proposal: 'proposal',
  方案中: 'proposal',
  报价中: 'proposal',
  won: 'won',
  已成交: 'won',
  成交: 'won',
  lost: 'lost',
  已输单: 'lost',
  输单: 'lost',
  已流失: 'lost',
};

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function customersOf(value: unknown): Customer[] {
  if (!Array.isArray(value)) return [];
  const rows: Customer[] = [];
  for (const raw of value) {
    if (raw === null || typeof raw !== 'object') continue;
    const item = raw as Partial<Customer>;
    if (
      typeof item.id !== 'string' ||
      typeof item.name !== 'string' ||
      typeof item.source !== 'string' ||
      typeof item.need !== 'string' ||
      typeof item.owner !== 'string' ||
      typeof item.amount !== 'number' ||
      !Number.isFinite(item.amount) ||
      item.amount < 0 ||
      typeof item.createdAt !== 'number' ||
      typeof item.updatedAt !== 'number' ||
      !isStage(item.stage)
    ) {
      continue;
    }
    const notes: Note[] = [];
    if (Array.isArray(item.notes)) {
      for (const rawNote of item.notes) {
        if (rawNote === null || typeof rawNote !== 'object') continue;
        const note = rawNote as Partial<Note>;
        if (
          typeof note.text === 'string' &&
          typeof note.at === 'number' &&
          typeof note.by === 'string'
        ) {
          notes.push({ text: note.text, at: note.at, by: note.by });
        }
      }
    }
    rows.push({
      id: item.id,
      name: item.name,
      source: item.source,
      need: item.need,
      stage: item.stage,
      owner: item.owner,
      amount: item.amount,
      notes: notes.slice(-MAX_NOTES),
      createdAt: item.createdAt,
      updatedAt: item.updatedAt,
    });
  }
  return rows;
}

function isStage(value: unknown): value is Stage {
  return (
    value === 'new' ||
    value === 'contacted' ||
    value === 'qualified' ||
    value === 'proposal' ||
    value === 'won' ||
    value === 'lost'
  );
}

function parseStage(value: string): Stage | null {
  return STAGE_ALIASES[value.trim().toLowerCase()] ?? STAGE_ALIASES[value.trim()] ?? null;
}

function stageLabel(stage: Stage): string {
  const found = STAGES.find((row) => row.stage === stage);
  return found === undefined ? stage : found.label;
}

function splitFields(args: string): string[] {
  return args.replace(/｜/g, '|').split('|').map((part) => part.trim());
}

function customerId(now: number): string {
  return 'K' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function findCustomer(customers: Customer[], id: string): Customer | undefined {
  const wanted = id.trim().toUpperCase();
  return customers.find((customer) => customer.id.toUpperCase() === wanted);
}

function moneyOf(value: string): number | null {
  const matched = /^(\d+(?:\.\d+)?)(万|w)?$/i.exec(value.trim().replace(/,/g, ''));
  if (matched === null) return null;
  const amount = Number(matched[1]);
  if (!Number.isFinite(amount) || amount < 0) return null;
  return Math.floor(matched[2] === undefined ? amount : amount * 10000);
}

function customerLine(customer: Customer): string {
  return (
    '  ' +
    customer.id +
    ' [' +
    stageLabel(customer.stage) +
    '] ' +
    customer.name +
    '｜' +
    customer.source +
    '｜负责人 ' +
    (customer.owner.length > 0 ? customer.owner : '未分配')
  );
}

export const crmFeature: FeatureModule = {
  id: 'crm',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const args = (ctx.command?.args ?? '').trim();
    const key = 'crm:customers:' + ctx.conversationId;
    const customers = customersOf(await ctx.kv.get(key));
    const managers = managersOf(ctx.feature.config('crm'));
    const manager = managers.includes(ctx.senderId);

    async function save(next: Customer[]): Promise<void> {
      await ctx.kv.set(key, next.slice(-MAX_CUSTOMERS), { ttlMs: TTL_MS });
    }

    if (name === '客户列表') {
      const filter = args.length > 0 ? parseStage(args.split(/\s+/)[0] ?? '') : null;
      const rows =
        filter === null ? customers : customers.filter((customer) => customer.stage === filter);
      if (rows.length === 0) {
        reply(
          filter === null
            ? '还没有客户。发 /新增客户 <名称>|<来源>|<需求>。'
            : '没有「' + stageLabel(filter) + '」阶段的客户。',
        );
        return;
      }
      const lines = rows.slice(-20).reverse().map(customerLine);
      reply('客户 ' + rows.length + ' 条：\n' + lines.join('\n'));
      return;
    }

    if (name === '新增客户') {
      const parts = splitFields(args);
      const customerName = (parts[0] ?? '').slice(0, MAX_NAME_CHARS);
      if (customerName.length === 0) {
        reply('用法：/新增客户 <名称>|<来源>|<需求>。');
        return;
      }
      if (customers.length >= MAX_CUSTOMERS) {
        reply('客户已到 ' + MAX_CUSTOMERS + ' 条上限，先 /删除客户 <ID> 清理。');
        return;
      }
      const customer: Customer = {
        id: customerId(ctx.receivedAt),
        name: customerName,
        source: (parts[1] ?? '未知来源').slice(0, MAX_TEXT_CHARS) || '未知来源',
        need: (parts[2] ?? '未填写需求').slice(0, MAX_TEXT_CHARS) || '未填写需求',
        stage: 'new',
        owner: ctx.senderId,
        amount: 0,
        notes: [],
        createdAt: ctx.receivedAt,
        updatedAt: ctx.receivedAt,
      };
      customers.push(customer);
      await save(customers);
      reply('已创建客户 ' + customer.id + '：' + customer.name + '。发 /跟进客户 ' + customer.id + '|<备注>。');
      return;
    }

    if (name === '客户详情') {
      const customer = findCustomer(customers, args.split(/\s+/)[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      if (!manager && customer.owner !== ctx.senderId) {
        reply('只有负责人或 crm.managers 可以查看客户详情。');
        return;
      }
      const notes = customer.notes
        .slice(-10)
        .reverse()
        .map((note) => '  · ' + note.by + '：' + note.text);
      reply(
        '客户 ' +
          customer.id +
          '\n名称：' +
          customer.name +
          '\n来源：' +
          customer.source +
          '\n需求：' +
          customer.need +
          '\n阶段：' +
          stageLabel(customer.stage) +
          '\n负责人：' +
          (customer.owner.length > 0 ? customer.owner : '未分配') +
          '\n金额：' +
          customer.amount +
          ' 元' +
          (notes.length > 0 ? '\n跟进记录：\n' + notes.join('\n') : '\n还没有跟进记录。'),
      );
      return;
    }

    if (name === '跟进客户') {
      const parts = splitFields(args);
      const customer = findCustomer(customers, parts[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      if (!manager && customer.owner !== ctx.senderId) {
        reply('只有负责人或 crm.managers 可以跟进这个客户。');
        return;
      }
      const note = (parts[1] ?? '').slice(0, MAX_TEXT_CHARS);
      if (note.length === 0) {
        reply('用法：/跟进客户 <ID>|<备注>。');
        return;
      }
      customer.notes.push({ text: note, at: ctx.receivedAt, by: ctx.senderId });
      customer.notes = customer.notes.slice(-MAX_NOTES);
      if (customer.stage === 'new') customer.stage = 'contacted';
      customer.updatedAt = ctx.receivedAt;
      await save(customers);
      reply('已记录 ' + customer.id + ' 的跟进，当前阶段：' + stageLabel(customer.stage) + '。');
      return;
    }

    if (name === '推进客户') {
      const parts = splitFields(args);
      const customer = findCustomer(customers, parts[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      if (!manager && customer.owner !== ctx.senderId) {
        reply('只有负责人或 crm.managers 可以推进这个客户。');
        return;
      }
      const stage = parseStage(parts[1] ?? '');
      if (stage === null) {
        reply('阶段可用：新线索 / 已联系 / 已验证 / 方案中 / 已成交 / 已输单。');
        return;
      }
      const note = (parts[2] ?? '').slice(0, MAX_TEXT_CHARS);
      customer.stage = stage;
      if (note.length > 0) {
        customer.notes.push({ text: note, at: ctx.receivedAt, by: ctx.senderId });
        customer.notes = customer.notes.slice(-MAX_NOTES);
      }
      customer.updatedAt = ctx.receivedAt;
      await save(customers);
      reply('已把 ' + customer.id + ' 推进到：' + stageLabel(stage) + '。');
      return;
    }

    if (name === '预计金额') {
      const parts = splitFields(args);
      const customer = findCustomer(customers, parts[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      if (!manager && customer.owner !== ctx.senderId) {
        reply('只有负责人或 crm.managers 可以填写预计金额。');
        return;
      }
      const amount = moneyOf(parts[1] ?? '');
      if (amount === null) {
        reply('用法：/预计金额 <ID>|<金额>。金额支持 1999、1999.5、1.2万。');
        return;
      }
      customer.amount = amount;
      customer.updatedAt = ctx.receivedAt;
      await save(customers);
      reply('已记录 ' + customer.id + ' 的预计金额：' + amount + ' 元。');
      return;
    }

    if (name === '成交客户') {
      const parts = splitFields(args);
      const customer = findCustomer(customers, parts[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      if (!manager && customer.owner !== ctx.senderId) {
        reply('只有负责人或 crm.managers 可以标记成交。');
        return;
      }
      const amount = moneyOf(parts[1] ?? '');
      if (amount === null) {
        reply('用法：/成交客户 <ID>|<金额>。金额支持 1999、1999.5、1.2万。');
        return;
      }
      customer.stage = 'won';
      customer.amount = amount;
      customer.updatedAt = ctx.receivedAt;
      await save(customers);
      reply('已标记成交 ' + customer.id + '：' + customer.name + '，金额 ' + amount + ' 元。');
      return;
    }

    if (name === '输单客户') {
      const parts = splitFields(args);
      const customer = findCustomer(customers, parts[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      if (!manager && customer.owner !== ctx.senderId) {
        reply('只有负责人或 crm.managers 可以标记输单。');
        return;
      }
      customer.stage = 'lost';
      const reason = (parts[1] ?? '未填写原因').slice(0, MAX_TEXT_CHARS) || '未填写原因';
      customer.notes.push({ text: '输单：' + reason, at: ctx.receivedAt, by: ctx.senderId });
      customer.notes = customer.notes.slice(-MAX_NOTES);
      customer.updatedAt = ctx.receivedAt;
      await save(customers);
      reply('已标记 ' + customer.id + ' 输单：' + reason + '。');
      return;
    }

    if (name === '销售漏斗') {
      if (customers.length === 0) {
        reply('还没有客户数据。先 /新增客户。');
        return;
      }
      const counts = STAGES.map((row) => {
        const count = customers.filter((customer) => customer.stage === row.stage).length;
        return row.label + ' ' + count;
      });
      let pipeline = 0;
      let wonAmount = 0;
      for (const customer of customers) {
        if (customer.stage === 'won') {
          wonAmount += customer.amount;
        } else if (customer.stage !== 'lost') {
          pipeline += customer.amount;
        }
      }
      const won = customers.filter((customer) => customer.stage === 'won').length;
      const conversion = customers.length === 0 ? 0 : (won / customers.length) * 100;
      reply(
        '销售漏斗：\n' +
          counts.join('｜') +
          '\n客户总数 ' +
          customers.length +
          '，成交 ' +
          won +
          '，成交率 ' +
          conversion.toFixed(1) +
          '%。\n管线金额 ' +
          pipeline +
          ' 元，已成交金额 ' +
          wonAmount +
          ' 元。',
      );
      return;
    }

    if (name === '我的客户') {
      const mine = customers.filter((customer) => customer.owner === ctx.senderId);
      if (mine.length === 0) {
        reply('你名下还没有客户。发 /新增客户 或让管理员 /分配客户。');
        return;
      }
      const lines = mine.slice(-20).reverse().map(customerLine);
      reply('我的客户 ' + mine.length + ' 条：\n' + lines.join('\n'));
      return;
    }

    if (name === '分配客户') {
      if (!manager) {
        reply('只有配置在 crm.managers 里的销售管理员可以分配客户。');
        return;
      }
      const parts = splitFields(args);
      const customer = findCustomer(customers, parts[0] ?? '');
      if (customer === undefined) {
        reply('没有找到这个客户 ID。');
        return;
      }
      const owner = (parts[1] ?? '').slice(0, MAX_NAME_CHARS);
      if (owner.length === 0) {
        reply('用法：/分配客户 <ID>|<负责人平台ID>。');
        return;
      }
      customer.owner = owner;
      customer.updatedAt = ctx.receivedAt;
      await save(customers);
      reply('已把 ' + customer.id + ' 分配给 ' + owner + '。');
      return;
    }

    if (name === '删除客户') {
      if (!manager) {
        reply('只有配置在 crm.managers 里的销售管理员可以删除客户。');
        return;
      }
      const id = args.split(/\s+/)[0] ?? '';
      const index = customers.findIndex((customer) => customer.id.toUpperCase() === id.toUpperCase());
      if (index < 0) {
        reply('没有找到这个客户 ID。');
        return;
      }
      const [removed] = customers.splice(index, 1);
      await save(customers);
      reply('已删除 ' + (removed?.id ?? id) + '。');
      return;
    }
  },
};

export default crmFeature;
