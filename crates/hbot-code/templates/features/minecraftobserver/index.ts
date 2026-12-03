// Minecraft 服务器状态：只读 mcsrvstat.us 的公开查询接口。
//
// 默认关闭。打开前把 `api.mcsrvstat.us` 加进 `permissions.http`。
// 这是单次查询；ZeroBot 原插件的订阅/定时推送没有接进来，不假装有。
import { reply, type FeatureModule } from 'hbot';

const MAX_HOST_CHARS = 120;

interface MinecraftPlayers {
  online?: unknown;
  max?: unknown;
}

interface MinecraftMotd {
  clean?: unknown;
}

interface MinecraftStatus {
  online?: unknown;
  hostname?: unknown;
  ip?: unknown;
  port?: unknown;
  players?: MinecraftPlayers;
  version?: unknown;
  software?: unknown;
  motd?: MinecraftMotd;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function numberText(value: unknown): string {
  const number = Number(value);
  return Number.isFinite(number) ? String(Math.trunc(number)) : '未知';
}

function hostOf(args: string): string {
  let host = args.trim();
  if (host.startsWith('服务器状态')) host = host.slice('服务器状态'.length).trim();
  host = host.replace(/^https?:\/\//i, '').replace(/\/.*$/, '');
  if (!/^[A-Za-z0-9._:-]+$/.test(host)) return '';
  return host.slice(0, MAX_HOST_CHARS);
}

function motdOf(motd: MinecraftMotd | undefined): string {
  const clean = motd?.clean;
  if (!Array.isArray(clean)) return '';
  const lines = clean
    .filter((line): line is string => typeof line === 'string')
    .map((line) => line.replace(/§[0-9A-FK-OR]/gi, '').trim())
    .filter((line) => line !== '');
  return lines.join(' / ').slice(0, 220);
}

export const minecraftObserverFeature: FeatureModule = {
  id: 'minecraftobserver',
  async onMessage(ctx) {
    const host = hostOf(ctx.command?.args ?? '');
    if (host === '') {
      reply('用法：/mc play.hypixel.net，或 /mc 服务器状态 play.hypixel.net；只查询一次。');
      return;
    }

    try {
      const response = await ctx.http.get('https://api.mcsrvstat.us/3/' + host, {
        timeoutMs: 8000,
        headers: { Accept: 'application/json', 'User-Agent': 'Mozilla/5.0 (compatible; hbot-community)' },
      });
      if (response.status !== 200) {
        reply('Minecraft 查询接口返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as MinecraftStatus;
      if (data.online !== true) {
        reply('Minecraft 服务器「' + host + '」当前离线或不可达。');
        return;
      }
      const address = textOf(data.hostname, 120) || textOf(data.ip, 120) || host;
      const port = Number(data.port);
      const online = numberText(data.players?.online);
      const max = numberText(data.players?.max);
      const version = textOf(data.version, 100) || '未知';
      const software = textOf(data.software, 60);
      const motd = motdOf(data.motd) || '（无 MOTD）';
      const lines = [
        'Minecraft 服务器：' + address + (Number.isFinite(port) ? ':' + String(port) : ''),
        '状态：在线',
        '玩家：' + online + ' / ' + max,
        '版本：' + version + (software === '' ? '' : '（' + software + '）'),
        'MOTD：' + motd,
        '只查询一次；订阅和定时推送没有接入。',
      ];
      reply(lines.join('\n'));
    } catch (error) {
      ctx.log('Minecraft 服务器查询失败：' + String(error));
      reply(
        'Minecraft 服务器查询失败：检查 hbot.json 的 permissions.http 是否允许 api.mcsrvstat.us，' +
          '以及本会话是否已打开 Minecraft 服务器状态。',
      );
    }
  },
};

export default minecraftObserverFeature;
