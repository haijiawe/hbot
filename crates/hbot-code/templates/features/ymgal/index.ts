// 月幕 Galgame 公开档案查询：OAuth2 client credentials + 列表搜索 + 详情。
//
// 默认关闭。打开前：
// 1. `capabilities.send` 必须有（只有非限制级条目才会发封面）；
// 2. `permissions.http` 允许 `www.ymgal.games` 与 `cdn.ymgal.games`；
// 3. 在功能配置里填 `clientId` / `clientSecret`。凭据只从 `ctx.feature.config('ymgal')`
//    读取，**不写进项目代码**；月幕文档提供的公共凭据也按这个方式填。
//
// 只读公开档案：不登录用户、不写收藏/评分、不抓站内私密内容。
// `restricted === true` 的档案只回文字元数据，不发送封面；详情拿不到时同样不发图。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const TOKEN_URL = 'https://www.ymgal.games/oauth/token';
const SEARCH_URL = 'https://www.ymgal.games/open/archive/search-game';
const DETAIL_URL = 'https://www.ymgal.games/open/archive';
const MAX_INPUT_CHARS = 80;
const TOKEN_MARGIN_MS = 60_000;

interface YmgalConfig {
  clientId: string;
  clientSecret: string;
}

interface TokenResponse {
  access_token?: unknown;
  expires_in?: unknown;
}

interface SearchItem {
  id?: unknown;
  name?: unknown;
  chineseName?: unknown;
  releaseDate?: unknown;
  haveChinese?: unknown;
  mainImg?: unknown;
  orgName?: unknown;
}

interface SearchResponse {
  success?: unknown;
  msg?: unknown;
  data?: { result?: SearchItem[] };
}

interface GameDetail {
  gid?: unknown;
  name?: unknown;
  chineseName?: unknown;
  releaseDate?: unknown;
  haveChinese?: unknown;
  typeDesc?: unknown;
  restricted?: unknown;
  mainImg?: unknown;
}

interface DetailResponse {
  success?: unknown;
  msg?: unknown;
  data?: { game?: GameDetail };
}

interface CachedToken {
  key: string;
  value: string;
  expiresAt: number;
}

let cachedToken: CachedToken | null = null;

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function idOf(value: unknown): string {
  if (typeof value === 'string') return value.trim().slice(0, 32);
  if (typeof value === 'number' && Number.isSafeInteger(value)) return String(value);
  return '';
}

function configOf(ctx: MessageCtx): YmgalConfig | null {
  const raw = ctx.feature.config('ymgal');
  if (raw === null || typeof raw !== 'object') return null;
  const record = raw as { clientId?: unknown; clientSecret?: unknown };
  const clientId = textOf(record.clientId, 200);
  const clientSecret = textOf(record.clientSecret, 200);
  if (clientId === '' || clientSecret === '') return null;
  return { clientId, clientSecret };
}

async function accessToken(ctx: MessageCtx, config: YmgalConfig): Promise<string> {
  const key = config.clientId + '\u0000' + config.clientSecret;
  if (cachedToken !== null && cachedToken.key === key && Date.now() < cachedToken.expiresAt) {
    return cachedToken.value;
  }

  const url =
    TOKEN_URL +
    '?grant_type=client_credentials&client_id=' +
    encodeURIComponent(config.clientId) +
    '&client_secret=' +
    encodeURIComponent(config.clientSecret) +
    '&scope=public';
  const response = await ctx.http.get(url, {
    timeoutMs: 8000,
    headers: { Accept: 'application/json;charset=utf-8' },
  });
  if (response.status !== 200) throw new Error('TOKEN_HTTP_' + response.status);

  const payload = JSON.parse(response.body) as TokenResponse;
  const token = textOf(payload.access_token, 4096);
  if (token === '') throw new Error('TOKEN_EMPTY');
  const expiresIn =
    typeof payload.expires_in === 'number' && Number.isFinite(payload.expires_in)
      ? Math.max(60, Math.min(3600, Math.floor(payload.expires_in)))
      : 600;
  cachedToken = {
    key,
    value: token,
    expiresAt: Date.now() + Math.max(30_000, expiresIn * 1000 - TOKEN_MARGIN_MS),
  };
  return token;
}

async function getJson(
  ctx: MessageCtx,
  url: string,
  token: string,
): Promise<SearchResponse & DetailResponse> {
  const response = await ctx.http.get(url, {
    timeoutMs: 8000,
    headers: {
      Accept: 'application/json;charset=utf-8',
      Authorization: 'Bearer ' + token,
      version: '1',
    },
  });
  if (response.status !== 200) throw new Error('HTTP_' + response.status);
  return JSON.parse(response.body) as SearchResponse & DetailResponse;
}

function hasChinese(value: boolean | null): string {
  if (value === true) return '有';
  if (value === false) return '无';
  return '未知';
}

function boolOrNull(value: unknown): boolean | null {
  if (value === true || value === 'true') return true;
  if (value === false || value === 'false') return false;
  return null;
}

function metaLine(label: string, value: string): string {
  return label + '：' + (value === '' ? '未知' : value);
}

export const ymgalFeature: FeatureModule = {
  id: 'ymgal',
  async onMessage(ctx) {
    const keyword = (ctx.command?.args ?? '').trim().slice(0, MAX_INPUT_CHARS);
    if (keyword === '') {
      reply('用法：/galgame 近月少女的礼仪；查询月幕公开档案，需要先配置月幕 OAuth 凭据。');
      return;
    }

    const config = configOf(ctx);
    if (config === null) {
      reply(
        '未配置月幕凭据：在功能配置 ymgal 里填 clientId 与 clientSecret。' +
          '月幕官方文档提供公共测试凭据；不要写进项目代码。',
      );
      return;
    }

    let token = '';
    try {
      token = await accessToken(ctx, config);
    } catch {
      reply('月幕鉴权失败，请检查功能配置里的 clientId / clientSecret 是否正确、是否已允许 www.ymgal.games。');
      return;
    }

    let search: SearchResponse & DetailResponse;
    try {
      search = await getJson(
        ctx,
        SEARCH_URL +
          '?mode=list&keyword=' +
          encodeURIComponent(keyword) +
          '&pageNum=1&pageSize=3',
        token,
      );
    } catch (error) {
      ctx.log('月幕搜索失败：' + String(error));
      reply('月幕接口暂时不可用，稍后再试。');
      return;
    }

    if (search.success === false) {
      reply('月幕接口返回错误：' + (textOf(search.msg, 80) || '未知错误') + '。');
      return;
    }
    const results = search.data?.result;
    if (!Array.isArray(results) || results.length === 0) {
      reply('月幕没有找到「' + keyword + '」的公开档案。');
      return;
    }

    const top = results[0];
    const gid = idOf(top.id);
    const name = textOf(top.name, 160);
    const chineseName = textOf(top.chineseName, 160);
    const orgName = textOf(top.orgName, 80);
    const releaseDate = textOf(top.releaseDate, 32);
    const listImage = textOf(top.mainImg, 4096);
    if (gid === '' || (name === '' && chineseName === '')) {
      reply('月幕返回的条目缺少 id 或名称，暂时无法展示。');
      return;
    }

    // 列表接口不带 `restricted`，必须再查一次详情才能决定是否发封面。
    let detail: GameDetail | null = null;
    try {
      const response = await getJson(
        ctx,
        DETAIL_URL + '?gid=' + encodeURIComponent(gid),
        token,
      );
      if (response.success !== false && response.data?.game !== undefined) {
        detail = response.data.game;
      }
    } catch (error) {
      ctx.log('月幕详情失败：' + String(error));
    }

    const restricted = detail === null ? null : boolOrNull(detail.restricted);
    const title = chineseName !== '' ? chineseName : name;
    const original = name !== '' && name !== title ? ' / ' + name : '';
    const typeDesc = textOf(detail?.typeDesc ?? '', 80);
    const detailImage = textOf(detail?.mainImg ?? '', 4096);
    const imageUrl = detailImage !== '' ? detailImage : listImage;
    const haveChinese = hasChinese(boolOrNull(detail?.haveChinese ?? top.haveChinese));

    let imageNote = '';
    if (restricted === false && /^https?:\/\//i.test(imageUrl)) {
      try {
        await ctx.sendImage(ctx.conversationId, imageUrl);
      } catch (error) {
        ctx.log('月幕封面发送失败：' + String(error));
        imageNote = '（封面发送失败，检查 capabilities.send 与 permissions.http）';
      }
    }

    let message =
      '《' +
      title +
      original +
      '》\n' +
      metaLine('品牌', orgName) +
      '｜' +
      metaLine('发售', releaseDate) +
      '｜中文：' +
      haveChinese +
      '\n';
    if (typeDesc !== '') message += metaLine('类型', typeDesc) + '\n';
    message += '月幕：https://www.ymgal.games/ga' + gid;
    if (restricted === true) {
      message += '\n该档案含限制级发行版，按本站规则不发送封面。';
    } else if (restricted === null) {
      message += '\n限制级信息未确认，未发送封面。';
    }
    if (imageNote !== '') message += '\n' + imageNote;
    reply(message);
  },
};

export default ymgalFeature;
