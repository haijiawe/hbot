// 动漫角色识图：AnimeTrace 的公开 `/v1/search`。
//
// 接口接受 form-urlencoded 的 `url=<图片直链>&is_multi=1`，所以用 `ctx.http.post`；
// 不下载图片字节。Telegram 只给 file_id 时提示用直链。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const ENDPOINT = 'https://api.animetrace.com/v1/search';

type Character = { work?: string; character?: string };
type Box = { character?: Character[]; not_confident?: boolean };
type Response = { code?: number; data?: Box[]; message?: string };

function imageUrlOf(ctx: MessageCtx): string | undefined {
  const first = ((ctx.command?.args ?? '').trim().split(/\s+/, 1)[0] ?? '');
  if (/^https?:\/\//i.test(first)) return first;
  for (const attachment of ctx.attachments ?? []) {
    if (attachment.kind === 'image' && attachment.url) return attachment.url;
  }
  return undefined;
}

function labelOf(item: Character): string {
  const character = (item.character ?? '').trim();
  const work = (item.work ?? '').trim();
  if (character !== '' && work !== '') return character + '（' + work + '）';
  return character || work || '';
}

export const animeTraceFeature: FeatureModule = {
  id: 'animetrace',
  async onMessage(ctx: MessageCtx) {
    const explicit = ctx.command !== undefined;
    const url = imageUrlOf(ctx);
    if (!url) {
      if (explicit) {
        reply('用法：/识图 <图片直链>；也可以直接发图片。当前平台没有给出可访问的图片 URL 时只能用直链。');
      }
      return;
    }

    let payload: Response;
    try {
      const body = 'url=' + encodeURIComponent(url) + '&is_multi=1';
      const response = await ctx.http.post(ENDPOINT, body, {
        contentType: 'application/x-www-form-urlencoded',
        timeoutMs: 20000,
        maxBytes: 512 * 1024,
        headers: { Accept: 'application/json' },
      });
      if (response.status !== 200) {
        if (explicit) reply('识图服务返回 HTTP ' + response.status + '，请稍后再试。');
        return;
      }
      payload = JSON.parse(response.body) as Response;
    } catch (error) {
      ctx.log('animetrace 请求失败：' + String(error));
      if (explicit) {
        if (String(error).includes('HBOT_HTTP_DENIED')) {
          reply('识图需要 permissions.http 允许 api.animetrace.com。');
        } else {
          reply('识图服务暂时不可用，请稍后再试。');
        }
      }
      return;
    }

    if (payload.code !== 0) {
      if (explicit) reply('识图失败：' + (payload.message ?? '服务返回错误'));
      return;
    }
    const boxes = Array.isArray(payload.data) ? payload.data : [];
    const lines: string[] = [];
    for (const box of boxes) {
      const characters = box.character ?? [];
      const first = characters.find((item) => labelOf(item) !== '');
      if (first === undefined) continue;
      const line = labelOf(first);
      if (!lines.includes(line)) lines.push(line);
      if (lines.length >= 3) break;
    }
    if (lines.length === 0) {
      if (explicit) reply('没有识别出角色，换一张更清晰的图试试。');
      return;
    }
    reply('识别结果：\n' + lines.map((line, index) => index + 1 + '. ' + line).join('\n'));
  },
};

export default animeTraceFeature;
