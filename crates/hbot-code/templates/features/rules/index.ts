// 群规：纯文本功能包的最小例子。
//
// 它不需要 KV、不需要模型、不需要平台动作；`feature.json` 的 `capabilities` 是空数组。
// 要改成别的固定文案，只动这个文件，不用碰 `src/main.ts`。
import { reply, type FeatureModule } from 'hbot';

export const GROUP_RULES = [
  '群规：',
  '1. 不发广告、刷屏、外挂、代练和陌生链接。',
  '2. 有问题先看群公告；需要人工处理请找管理员。',
  '3. 不公开他人隐私，不冒充管理员。',
].join('\n');

export const rulesFeature: FeatureModule = {
  id: 'rules',
  async onMessage() {
    reply(GROUP_RULES);
  },
};

export default rulesFeature;
