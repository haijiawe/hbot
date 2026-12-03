// 随机猫 GIF：cataas.com 的公开 `/cat/gif` 端点。
//
// 原 ZeroBot `gif` 是“群友头像合成 GIF”；宿主没有头像合成/图片编码能力，
// 所以这里是一个明确标注的替代实现：发一张随机猫动图，不冒充头像合成。
import { reply, type FeatureModule, type MessageCtx } from 'hbot';

const URL = 'https://cataas.com/cat/gif';

function isConfigurationError(error: unknown): boolean {
  const message = String(error);
  return message.includes('HBOT_HTTP_DENIED') || message.includes('permissions.http');
}

export const gifFeature: FeatureModule = {
  id: 'gif',
  async onMessage(ctx: MessageCtx) {
    try {
      await ctx.sendImage(ctx.conversationId, URL);
    } catch (error) {
      ctx.log('gif 发送失败：' + String(error));
      if (isConfigurationError(error)) {
        reply('随机猫 GIF 需要 permissions.http 允许 cataas.com，并开启 capabilities.send。');
      } else {
        reply('猫图暂时拿不到，请稍后再试。');
      }
    }
  },
};

export default gifFeature;
