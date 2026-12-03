// 原神玩家公开资料：只读 Enka.Network 的角色橱窗摘要。
//
// 默认关闭，打开前让 `permissions.http` 允许 `enka.network`。
// 不是完整面板图：只显示昵称、UID、冒险等阶、世界等级、成就、深渊和展示角色数量；
// 不登录、不读米游社 Cookie、不渲染圣遗物/武器详情。
import { reply, type FeatureModule } from 'hbot';

const API_PREFIX = 'https://enka.network/api/uid/';
const UID_RE = /^\d{6,12}$/;
const MAX_SIGNATURE_CHARS = 80;

interface PlayerInfo {
  nickname?: unknown;
  level?: unknown;
  signature?: unknown;
  worldLevel?: unknown;
  finishAchievementNum?: unknown;
  towerFloorIndex?: unknown;
  towerLevelIndex?: unknown;
  showAvatarInfoList?: unknown;
}

interface EnkaResponse {
  playerInfo?: PlayerInfo;
  avatarInfoList?: unknown;
  uid?: unknown;
  region?: unknown;
  error?: unknown;
}

const REGIONS: Record<string, string> = {
  cn: '国服',
  asia: '亚服',
  eu: '欧服',
  na: '美服',
  tw: '繁中服',
};

function textOf(value: unknown, max: number): string {
  if (typeof value !== 'string') return '';
  return value.replace(/\s+/g, ' ').trim().slice(0, max);
}

function numberOf(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? Math.trunc(value) : null;
}

function countOf(value: unknown): number {
  return Array.isArray(value) ? value.length : 0;
}

function maxLevelOf(value: unknown): number | null {
  if (!Array.isArray(value)) return null;
  let max: number | null = null;
  for (const item of value) {
    if (item === null || typeof item !== 'object') continue;
    const level = numberOf((item as { level?: unknown }).level);
    if (level !== null && (max === null || level > max)) max = level;
  }
  return max;
}

function regionOf(value: unknown): string {
  const raw = textOf(value, 16).toUpperCase();
  return raw === '' ? '' : (REGIONS[raw.toLowerCase()] ?? raw);
}

function abyssOf(floorValue: unknown, roomValue: unknown): string {
  const floor = numberOf(floorValue) ?? 0;
  const room = numberOf(roomValue) ?? 0;
  if (floor <= 0) return '未记录';
  return '第' + floor + '层' + (room > 0 ? '第' + room + '间' : '');
}

function profileSummary(data: EnkaResponse, uid: string): string {
  const player: PlayerInfo = data.playerInfo ?? {};
  const nickname = textOf(player.nickname, 60) || '未知';
  const level = numberOf(player.level);
  const worldLevel = numberOf(player.worldLevel);
  const achievements = numberOf(player.finishAchievementNum);
  const showcase = countOf(player.showAvatarInfoList);
  const detailed = countOf(data.avatarInfoList);
  const characters = Math.max(showcase, detailed);
  const maxLevel = maxLevelOf(player.showAvatarInfoList) ?? maxLevelOf(data.avatarInfoList);
  const region = regionOf(data.region);
  const signature = textOf(player.signature, MAX_SIGNATURE_CHARS);

  const lines = [
    '原神玩家：' + nickname,
    'UID：' +
      uid +
      (region === '' ? '' : '（' + region + '）') +
      '｜冒险等阶：' +
      (level === null ? '未知' : String(level)) +
      '｜世界等级：' +
      (worldLevel === null ? '未知' : String(worldLevel)),
    '成就：' +
      (achievements === null ? '未知' : String(achievements)) +
      '｜深境螺旋：' +
      abyssOf(player.towerFloorIndex, player.towerLevelIndex),
    '角色橱窗：' +
      String(characters) +
      ' 个' +
      (maxLevel === null ? '' : '（展示最高 Lv.' + String(maxLevel) + '）'),
  ];
  if (signature !== '') lines.push('签名：' + signature);
  return lines.join('\n');
}

export const kokomiFeature: FeatureModule = {
  id: 'kokomi',
  async onMessage(ctx) {
    const input = (ctx.command?.args ?? '').trim().slice(0, 32);
    if (!UID_RE.test(input)) {
      reply('用法：/kokomi 100000001；查询 Enka.Network 公开角色橱窗，只显示玩家摘要。');
      return;
    }

    let response: { status: number; body: string };
    try {
      response = await ctx.http.get(API_PREFIX + input, {
        timeoutMs: 8000,
        headers: {
          Accept: 'application/json',
          'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)',
        },
      });
    } catch (error) {
      ctx.log('原神资料请求失败：' + String(error));
      reply('原神资料接口暂时不可用。检查 permissions.http 是否允许 enka.network。');
      return;
    }

    if (response.status === 404) {
      reply('没有找到这个 UID 的公开角色橱窗。请确认 UID，或在游戏里打开「角色展示柜」。');
      return;
    }
    if (response.status === 424) {
      reply('Enka.Network 正在维护或暂时不可用，稍后再试。');
      return;
    }
    if (response.status === 429) {
      reply('Enka.Network 限流了，等一分钟再试。');
      return;
    }
    if (response.status !== 200) {
      reply('原神资料接口返回 HTTP ' + response.status + '，稍后再试。');
      return;
    }

    let data: EnkaResponse;
    try {
      data = JSON.parse(response.body) as EnkaResponse;
    } catch {
      reply('原神资料接口返回了无法解析的内容，稍后再试。');
      return;
    }
    const apiError = textOf(data.error, 80);
    if (apiError !== '') {
      reply('Enka 返回错误：' + apiError + '。');
      return;
    }
    if (data.playerInfo === undefined || data.playerInfo === null) {
      reply('这个 UID 没有公开的玩家名片，可能未开启角色展示柜。');
      return;
    }

    const uid = textOf(data.uid, 20) || input;
    reply(profileSummary(data, uid));
  },
};

export default kokomiFeature;
