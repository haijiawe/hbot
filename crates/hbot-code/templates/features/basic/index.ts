// basic 功能包：把共用基础命令接到功能包路由上。
//
// 命令的实际处理在 `src/basic.ts`；模板和 preset 共用同一份实现，
// 避免 `/ping`、`/关于`、`/我的ID` 在两条脚手架路径里漂移。
import { type FeatureModule } from 'hbot';
import { handleBasic } from '../../basic';

export const basicFeature: FeatureModule = {
  id: 'basic',
  async onMessage(ctx) {
    await handleBasic(ctx);
  },
};

export default basicFeature;
