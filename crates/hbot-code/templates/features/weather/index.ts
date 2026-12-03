// 天气：演示「可选外部 API」的功能包。
//
// 它默认关闭，因为打开后要同时满足两件事：
// 1. `hbot.json` 的 `permissions.http` 允许 `wttr.in`；
// 2. 会话面板里把天气功能打开，并可配置默认城市。
//
// 配置：{ "city": "北京" }；命令参数优先于配置。
import { reply, type FeatureModule } from 'hbot';

const MAX_CITY_CHARS = 40;
const DEFAULT_CITY = '北京';

interface Wttr {
  current_condition?: Array<{
    temp_C?: string;
    FeelsLikeC?: string;
    humidity?: string;
    windspeedKmph?: string;
    weatherDesc?: Array<{ value?: string }>;
  }>;
}

function cityOf(config: unknown, args: string): string {
  const fromArgs = args.trim();
  if (fromArgs !== '') return fromArgs.slice(0, MAX_CITY_CHARS);
  if (config !== null && typeof config === 'object') {
    const value = (config as { city?: unknown }).city;
    if (typeof value === 'string' && value.trim() !== '') {
      return value.trim().slice(0, MAX_CITY_CHARS);
    }
  }
  return DEFAULT_CITY;
}

export const weatherFeature: FeatureModule = {
  id: 'weather',
  async onMessage(ctx) {
    const city = cityOf(ctx.feature.config('weather'), ctx.command?.args ?? '');
    const url =
      'https://wttr.in/' + encodeURIComponent(city) + '?format=j1&lang=zh';
    try {
      const response = await ctx.http.get(url, { timeoutMs: 8000 });
      if (response.status !== 200) {
        reply('天气服务返回 HTTP ' + response.status + '，稍后再试。');
        return;
      }
      const data = JSON.parse(response.body) as Wttr;
      const current = data.current_condition?.[0];
      if (!current) {
        reply('没有解析到「' + city + '」的天气，请换个城市名试试。');
        return;
      }
      const description = current.weatherDesc?.[0]?.value ?? '未知';
      reply(
        city +
          '：' +
          description +
          '，' +
          (current.temp_C ?? '?') +
          '°C（体感 ' +
          (current.FeelsLikeC ?? '?') +
          '°C），湿度 ' +
          (current.humidity ?? '?') +
          '%，风速 ' +
          (current.windspeedKmph ?? '?') +
          ' km/h。',
      );
    } catch (error) {
      ctx.log('天气查询失败：' + String(error));
      reply(
        '天气查询失败：检查 hbot.json 的 permissions.http 是否允许 wttr.in，' +
          '以及本会话是否已打开天气功能。',
      );
    }
  },
};

export default weatherFeature;
