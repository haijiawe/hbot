// Warframe 世界状态：读取公开的 PC 世界状态接口，只返回三个开放地图周期。
//
// 默认关闭。打开前把 `api.warframestat.us` 加进 `permissions.http`。
// 不接账号、不查紫卡/市场价；接口字段缺失时明确写“未知”，不猜。
import { reply, type FeatureModule } from 'hbot';

interface Cycle {
  state?: unknown;
  timeLeft?: unknown;
  isDay?: unknown;
}

interface WorldState {
  cetusCycle?: Cycle;
  vallisCycle?: Cycle;
  cambionCycle?: Cycle;
}

function textOf(value: unknown, max: number): string {
  return typeof value === 'string' ? value.trim().slice(0, max) : '';
}

function cycleLine(
  label: string,
  cycle: Cycle | undefined,
  stateText: (cycle: Cycle) => string,
): string {
  if (cycle === undefined || cycle === null) return label + '：未知';
  const state = stateText(cycle);
  const timeLeft = textOf(cycle.timeLeft, 40);
  return label + '：' + state + (timeLeft === '' ? '' : '，剩余 ' + timeLeft);
}

function cetusState(cycle: Cycle): string {
  if (typeof cycle.isDay === 'boolean') return cycle.isDay ? '白天' : '夜晚';
  const state = textOf(cycle.state, 20).toLowerCase();
  if (state === 'day') return '白天';
  if (state === 'night') return '夜晚';
  return state === '' ? '未知' : state;
}

function simpleState(cycle: Cycle): string {
  const state = textOf(cycle.state, 20);
  return state === '' ? '未知' : state;
}

export const warframeapiFeature: FeatureModule = {
  id: 'warframeapi',
  async onMessage(ctx) {
    try {
      const response = await ctx.http.get('https://api.warframestat.us/pc', {
        timeoutMs: 8000,
        headers: { Accept: 'application/json' },
      });
      if (response.status !== 200) {
        reply('Warframe 世界状态返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as WorldState;
      reply(
        'Warframe 世界状态（PC）：\n' +
          cycleLine('地球', data.cetusCycle, cetusState) +
          '\n' +
          cycleLine('金星', data.vallisCycle, simpleState) +
          '\n' +
          cycleLine('火卫二', data.cambionCycle, simpleState),
      );
    } catch (error) {
      ctx.log('Warframe 世界状态查询失败：' + String(error));
      reply(
        'Warframe 世界状态查询失败：检查 hbot.json 的 permissions.http 是否允许 api.warframestat.us，' +
          '以及本会话是否已打开 Warframe 功能。',
      );
    }
  },
};

export default warframeapiFeature;
