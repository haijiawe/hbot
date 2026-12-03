// 游戏组队：创建队伍、加入、列表、我的队伍和解散。
//
// 只在会话内维护 4 小时有效的组队帖；不接游戏好友/房间 API，也不自动拉人。
// 人数上限按创建时填的 2–20 人；队伍满员后从 /队伍列表 隐藏。
import { reply, type FeatureModule } from 'hbot';

const TTL_MS = 4 * 60 * 60 * 1000;
const MAX_TEAMS = 30;
const MAX_NOTE_CHARS = 120;

interface Team {
  id: string;
  game: string;
  size: number;
  note: string;
  owner: string;
  members: string[];
  at: number;
}

function teamsOf(value: unknown): Team[] {
  if (!Array.isArray(value)) return [];
  return value.filter((row): row is Team => {
    if (row === null || typeof row !== 'object') return false;
    const item = row as Partial<Team>;
    return (
      typeof item.id === 'string' &&
      typeof item.game === 'string' &&
      typeof item.size === 'number' &&
      Number.isInteger(item.size) &&
      item.size >= 2 &&
      item.size <= 20 &&
      typeof item.note === 'string' &&
      typeof item.owner === 'string' &&
      Array.isArray(item.members) &&
      item.members.every((member) => typeof member === 'string') &&
      typeof item.at === 'number'
    );
  });
}

function teamId(now: number): string {
  return 'T' + now.toString(36).toUpperCase() + Math.random().toString(36).slice(2, 5).toUpperCase();
}

function teamLine(team: Team): string {
  return (
    '  ' +
    team.id +
    ' ' +
    team.game +
    ' ' +
    team.members.length +
    '/' +
    team.size +
    (team.note.length > 0 ? '｜' + team.note : '')
  );
}

export const teamFeature: FeatureModule = {
  id: 'team',
  async onMessage(ctx) {
    const name = ctx.command?.name ?? '';
    const key = 'teams:' + ctx.conversationId;
    const teams = teamsOf(await ctx.kv.get(key));
    const args = (ctx.command?.args ?? '').trim();

    async function save(next: Team[]): Promise<void> {
      await ctx.kv.set(key, next.slice(-MAX_TEAMS), { ttlMs: TTL_MS });
    }

    if (name === '组队') {
      const parts = args.split(/\s+/).filter((part) => part.length > 0);
      const game = (parts[0] ?? '').slice(0, 40);
      const size = Number(parts[1] ?? '');
      const note = parts.slice(2).join(' ').slice(0, MAX_NOTE_CHARS);
      if (game.length === 0 || !Number.isInteger(size) || size < 2 || size > 20) {
        reply('用法：/组队 <游戏> <人数 2-20> [说明]。');
        return;
      }
      if (teams.length >= MAX_TEAMS) {
        reply('组队帖已到 ' + MAX_TEAMS + ' 条上限，等旧帖过期或先解散。');
        return;
      }
      const team: Team = {
        id: teamId(ctx.receivedAt),
        game,
        size,
        note: note.length > 0 ? note : '未填写说明',
        owner: ctx.senderId,
        members: [ctx.senderId],
        at: ctx.receivedAt,
      };
      teams.push(team);
      await save(teams);
      reply('已创建队伍 ' + team.id + '：' + team.game + '，1/' + team.size + '。发 /加入队伍 ' + team.id + '。');
      return;
    }

    if (name === '队伍列表') {
      const open = teams.filter((team) => team.members.length < team.size);
      if (open.length === 0) {
        reply('当前没有缺人的队伍。发 /组队 <游戏> <人数> [说明]。');
        return;
      }
      reply('缺人的队伍：\n' + open.slice(-10).reverse().map(teamLine).join('\n'));
      return;
    }

    if (name === '加入队伍') {
      const id = args.split(/\s+/)[0] ?? '';
      const team = teams.find((item) => item.id === id);
      if (team === undefined) {
        reply('没有找到队伍 ' + id + '。发 /队伍列表 看现有队伍。');
        return;
      }
      if (team.members.includes(ctx.senderId)) {
        reply('你已经在这个队伍里了。');
        return;
      }
      if (team.members.length >= team.size) {
        reply('队伍已经满了。');
        return;
      }
      team.members.push(ctx.senderId);
      await save(teams);
      reply('已加入 ' + team.id + '：' + team.game + '，' + team.members.length + '/' + team.size + '。');
      return;
    }

    if (name === '我的队伍') {
      const mine = teams.filter((team) => team.members.includes(ctx.senderId));
      if (mine.length === 0) {
        reply('你还没有队伍。发 /队伍列表 看看。');
        return;
      }
      reply('你的队伍：\n' + mine.map(teamLine).join('\n'));
      return;
    }

    if (name === '解散队伍') {
      const id = args.split(/\s+/)[0] ?? '';
      const team = teams.find((item) => item.id === id);
      if (team === undefined) {
        reply('没有找到队伍 ' + id + '。');
        return;
      }
      if (team.owner !== ctx.senderId) {
        reply('只有队长可以解散这个队伍。');
        return;
      }
      await save(teams.filter((item) => item.id !== id));
      reply('已解散队伍 ' + id + '。');
    }
  },
};

export default teamFeature;
