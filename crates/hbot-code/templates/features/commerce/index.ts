// 电商/销售：商品目录、下单、订单状态、发货、售前线索。
//
// 只做会话内台账：不接支付、不扣真实库存、不承诺物流时效。商品默认带 3 个
// 演示条目；`上架` / `下架` / `发货` / `完成订单` / 线索管理需要
// `commerce.managers` 里的平台 ID。库存扣减与订单写入在同一个 handler 内完成，
// 宿主对同一会话串行执行，不会出现两个下单同时读到同一份库存。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 30 * 24 * 60 * 60 * 1000;
const MAX_PRODUCTS = 100;
const MAX_ORDERS = 200;
const MAX_LEADS = 200;
const MAX_TEXT_CHARS = 300;

type OrderStatus = 'new' | 'shipped' | 'done';
type LeadStatus = 'new' | 'following' | 'closed';

interface Product {
  id: string;
  name: string;
  price: number;
  stock: number;
  desc: string;
}

interface Order {
  id: string;
  productId: string;
  name: string;
  price: number;
  qty: number;
  buyer: string;
  status: OrderStatus;
  at: number;
}

interface Lead {
  id: string;
  text: string;
  sender: string;
  status: LeadStatus;
  at: number;
  note?: string;
}

const DEFAULT_PRODUCTS: Product[] = [
  { id: 'P001', name: '演示商品 A', price: 99, stock: 20, desc: '替换成你的商品；这是本地示例' },
  { id: 'P002', name: '演示商品 B', price: 199, stock: 10, desc: '支持库存与订单状态演示' },
  { id: 'P003', name: '演示商品 C', price: 299, stock: 5, desc: '不接支付，发货由管理员手工标记' },
];

function managersOf(value: unknown): string[] {
  if (value === null || typeof value !== 'object' || Array.isArray(value)) return [];
  const raw = (value as Record<string, unknown>).managers;
  return Array.isArray(raw)
    ? raw.filter((item): item is string => typeof item === 'string' && item.trim().length > 0)
    : [];
}

function productsOf(value: unknown): Product[] | null {
  if (value === null || value === undefined) return null;
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Product => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Product>;
    return (
      typeof item.id === 'string' &&
      typeof item.name === 'string' &&
      typeof item.price === 'number' &&
      Number.isFinite(item.price) &&
      item.price >= 0 &&
      typeof item.stock === 'number' &&
      Number.isInteger(item.stock) &&
      item.stock >= 0 &&
      typeof item.desc === 'string'
    );
  });
}

function currentProducts(value: unknown): Product[] {
  return productsOf(value) ?? DEFAULT_PRODUCTS.map((product) => ({ ...product }));
}

function ordersOf(value: unknown): Order[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Order => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Order>;
    return (
      typeof item.id === 'string' &&
      typeof item.productId === 'string' &&
      typeof item.name === 'string' &&
      typeof item.price === 'number' &&
      typeof item.qty === 'number' &&
      typeof item.buyer === 'string' &&
      (item.status === 'new' || item.status === 'shipped' || item.status === 'done') &&
      typeof item.at === 'number'
    );
  });
}

function leadsOf(value: unknown): Lead[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Lead => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Lead>;
    return (
      typeof item.id === 'string' &&
      typeof item.text === 'string' &&
      typeof item.sender === 'string' &&
      (item.status === 'new' || item.status === 'following' || item.status === 'closed') &&
      typeof item.at === 'number'
    );
  });
}

function orderId(now: number): string {
  return 'O' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function leadId(now: number): string {
  return 'L' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function productId(now: number): string {
  return 'P' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 4).toUpperCase();
}

function orderStatusLabel(status: OrderStatus): string {
  if (status === 'shipped') return '已发货';
  if (status === 'done') return '已完成';
  return '待发货';
}

function leadStatusLabel(status: LeadStatus): string {
  if (status === 'following') return '跟进中';
  if (status === 'closed') return '已关闭';
  return '待跟进';
}

function orderLine(order: Order): string {
  return (
    '  ' +
    order.id +
    ' ' +
    order.name +
    ' ×' +
    order.qty +
    ' [' +
    orderStatusLabel(order.status) +
    '] ' +
    order.price * order.qty +
    ' 元'
  );
}

export const commerceFeature: FeatureModule = {
  id: 'commerce',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const catalogKey = 'catalog:' + ctx.conversationId;
    const ordersKey = 'orders:' + ctx.conversationId;
    const leadsKey = 'leads:' + ctx.conversationId;
    const products = currentProducts(await ctx.kv.get(catalogKey));
    const orders = ordersOf(await ctx.kv.get(ordersKey));
    const leads = leadsOf(await ctx.kv.get(leadsKey));
    const managers = managersOf(ctx.feature.config('commerce'));
    const manager = managers.includes(ctx.senderId);
    const args = (ctx.command?.args ?? '').trim();

    async function saveProducts(next: Product[]): Promise<void> {
      await ctx.kv.set(catalogKey, next.slice(0, MAX_PRODUCTS), { ttlMs: TTL_MS });
    }

    async function saveOrders(next: Order[]): Promise<void> {
      await ctx.kv.set(ordersKey, next.slice(-MAX_ORDERS), { ttlMs: TTL_MS });
    }

    async function saveLeads(next: Lead[]): Promise<void> {
      await ctx.kv.set(leadsKey, next.slice(-MAX_LEADS), { ttlMs: TTL_MS });
    }

    if (name === '商品') {
      if (products.length === 0) {
        reply('商品目录是空的。运营发 /上架 <名称>|<价格>|<库存>|<说明>。');
        return;
      }
      const lines = products.map(
        (product) =>
          '  ' + product.id + ' ' + product.name + '｜' + product.price + ' 元｜库存 ' + product.stock,
      );
      reply('商品目录：\n' + lines.join('\n') + '\n发 /下单 <商品ID> [数量]。');
      return;
    }

    if (name === '上架' || name === '下架' || name === '发货' || name === '完成订单' || name === '线索列表' || name === '跟进线索') {
      if (!manager) {
        reply('只有配置在 commerce.managers 里的运营管理员可以执行这个动作。');
        return;
      }
    }

    if (name === '上架') {
      const separator = args.includes('|') ? '|' : args.includes('｜') ? '｜' : '';
      if (separator.length === 0) {
        reply('用法：/上架 <名称>|<价格>|<库存>|<说明>。');
        return;
      }
      const parts = args.split(separator).map((part) => part.trim());
      const title = (parts[0] ?? '').slice(0, 80);
      const price = Number(parts[1] ?? '');
      const stock = Number(parts[2] ?? '');
      if (title.length === 0 || !Number.isFinite(price) || price < 0 || !Number.isInteger(stock) || stock < 0) {
        reply('名称不能为空，价格和库存必须是非负数字。用法：/上架 <名称>|<价格>|<库存>|<说明>。');
        return;
      }
      if (products.length >= MAX_PRODUCTS) {
        reply('商品已到 ' + MAX_PRODUCTS + ' 个上限，请先下架旧商品。');
        return;
      }
      const product: Product = {
        id: productId(ctx.receivedAt),
        name: title,
        price: Math.floor(price),
        stock: Math.min(9999, Math.floor(stock)),
        desc: (parts[3] ?? '未填写说明').slice(0, MAX_TEXT_CHARS),
      };
      products.push(product);
      await saveProducts(products);
      reply('已上架 ' + product.id + '：' + product.name + '，' + product.price + ' 元，库存 ' + product.stock + '。');
      return;
    }

    if (name === '下架') {
      const id = args.split(/\s+/)[0] ?? '';
      const next = products.filter((product) => product.id !== id);
      if (next.length === products.length) {
        reply('没有找到商品 ' + id + '。');
        return;
      }
      await saveProducts(next);
      reply('已下架 ' + id + '。');
      return;
    }

    if (name === '下单') {
      const parts = args.split(/\s+/).filter((part) => part.length > 0);
      const id = parts[0] ?? '';
      const qty = Number(parts[1] ?? '1');
      const product = products.find((item) => item.id === id);
      if (product === undefined) {
        reply('没有这个商品。发 /商品 看目录。');
        return;
      }
      if (!Number.isInteger(qty) || qty < 1 || qty > 99) {
        reply('数量必须是 1–99 的整数。');
        return;
      }
      if (product.stock < qty) {
        reply('库存不足：' + product.name + ' 只剩 ' + product.stock + ' 件。');
        return;
      }
      product.stock -= qty;
      const order: Order = {
        id: orderId(ctx.receivedAt),
        productId: product.id,
        name: product.name,
        price: product.price,
        qty,
        buyer: ctx.senderId,
        status: 'new',
        at: ctx.receivedAt,
      };
      orders.push(order);
      await saveProducts(products);
      await saveOrders(orders);
      reply(
        '下单成功：' +
          order.id +
          '，' +
          order.name +
          ' ×' +
          qty +
          '，合计 ' +
          order.price * qty +
          ' 元。这是本地台账，不接支付。',
      );
      return;
    }

    if (name === '订单') {
      const id = args.split(/\s+/)[0] ?? '';
      const order = orders.find((item) => item.id === id);
      if (order === undefined) {
        reply('没有找到订单 ' + id + '。');
        return;
      }
      if (!manager && order.buyer !== ctx.senderId) {
        reply('这个订单不属于你。');
        return;
      }
      reply(
        '订单 ' +
          order.id +
          '\n商品：' +
          order.name +
          ' ×' +
          order.qty +
          '\n金额：' +
          order.price * order.qty +
          ' 元\n状态：' +
          orderStatusLabel(order.status) +
          '\n下单人：' +
          order.buyer,
      );
      return;
    }

    if (name === '我的订单') {
      const mine = orders.filter((order) => order.buyer === ctx.senderId);
      if (mine.length === 0) {
        reply('你还没有订单。发 /商品 看目录。');
        return;
      }
      reply('你的订单：\n' + mine.slice(-10).reverse().map(orderLine).join('\n'));
      return;
    }

    if (name === '发货' || name === '完成订单') {
      const id = args.split(/\s+/)[0] ?? '';
      const order = orders.find((item) => item.id === id);
      if (order === undefined) {
        reply('没有找到订单 ' + id + '。');
        return;
      }
      if (name === '发货') {
        if (order.status !== 'new') {
          reply('订单当前是「' + orderStatusLabel(order.status) + '」，不能重复发货。');
          return;
        }
        order.status = 'shipped';
        await saveOrders(orders);
        reply('订单 ' + order.id + ' 已标记发货。');
        return;
      }
      if (order.status !== 'shipped') {
        reply('订单当前是「' + orderStatusLabel(order.status) + '」，先 /发货 再完成。');
        return;
      }
      order.status = 'done';
      await saveOrders(orders);
      reply('订单 ' + order.id + ' 已完成。');
      return;
    }

    if (name === '售前咨询') {
      const text = args.slice(0, MAX_TEXT_CHARS);
      if (text.length === 0) {
        reply('用法：/售前咨询 <需求或问题>。');
        return;
      }
      const lead: Lead = {
        id: leadId(ctx.receivedAt),
        text,
        sender: ctx.senderId,
        status: 'new',
        at: ctx.receivedAt,
      };
      leads.push(lead);
      await saveLeads(leads);
      reply('已记录售前线索 ' + lead.id + '，运营会跟进。也可以发 /转人工。');
      return;
    }

    if (name === '线索列表') {
      const open = leads.filter((lead) => lead.status !== 'closed');
      if (open.length === 0) {
        reply('当前没有未关闭的售前线索。');
        return;
      }
      reply(
        '售前线索 ' +
          open.length +
          ' 条：\n' +
          open
            .slice(-10)
            .reverse()
            .map((lead) => '  ' + lead.id + ' [' + leadStatusLabel(lead.status) + '] ' + lead.text.slice(0, 60))
            .join('\n'),
      );
      return;
    }

    if (name === '跟进线索') {
      const parts = args.split(/\s+/).filter((part) => part.length > 0);
      const id = parts[0] ?? '';
      const lead = leads.find((item) => item.id === id);
      if (lead === undefined) {
        reply('用法：/跟进线索 <ID> [备注]。');
        return;
      }
      lead.status = 'following';
      lead.note = parts.slice(1).join(' ').slice(0, MAX_TEXT_CHARS) || lead.note;
      await saveLeads(leads);
      reply('线索 ' + lead.id + ' 已标记跟进中。');
    }
  },
};

export default commerceFeature;
