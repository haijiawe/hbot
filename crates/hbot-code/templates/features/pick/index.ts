// 帮我选：纯随机，不读状态。
//
// `/选择 火锅 烧烤 面` 或 `/选择 火锅|烧烤|面`；选项最多 20 个。
import { reply, type FeatureModule } from 'hbot';

const MAX_OPTIONS = 20;

function optionsOf(args: string): string[] {
  return args
    .split(args.includes('|') ? '|' : /\s+/)
    .map((item) => item.trim())
    .filter((item) => item !== '')
    .slice(0, MAX_OPTIONS);
}

export const pickFeature: FeatureModule = {
  id: 'pick',
  async onMessage(ctx) {
    const options = optionsOf(ctx.command?.args ?? '');
    if (options.length === 0) {
      reply('用法：/选择 火锅 烧烤 面，或 /选择 火锅|烧烤|面');
      return;
    }
    if (options.length === 1) {
      reply('只有一个选项：' + options[0] + '。');
      return;
    }
    const picked = options[Math.floor(Math.random() * options.length)] as string;
    reply('选：' + picked + '。');
  },
};

export default pickFeature;
