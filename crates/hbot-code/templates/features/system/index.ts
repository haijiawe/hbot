// 系统菜单功能包：展示帮助与**本会话已经启用**的功能。
//
// 它演示四件事：
// 1. `feature.json` 的 `commands` 由宿主路由，`ctx.command` 已经说明是谁的命令；
// 2. `ctx.feature.list()` 返回清单 + 本会话开关，不需要自己读文件；
// 3. 功能包默认导出 `{ id, onMessage }`，由 `src/main.ts` 显式 import；
// 4. `replyKeyboard` 把最常用的命令做成消息内按钮（QQ 官方适配器渲染；其它平台退化为纯文本）。
import { replyKeyboard, type FeatureModule, type KeyboardButton } from 'hbot';

const INTRO = [
  '可用命令：',
  '  发 “/功能” 查看本会话已启用的全部功能',
  '  也可以直接点下面的按钮',
].join('\n');

/** 按钮候选：按常用程度排序，只保留本会话真正启用的命令。 */
const SHORTCUTS: { label: string; command: string; arg?: string }[] = [
  { label: '帮助', command: '帮助' },
  { label: '功能', command: '功能' },
  { label: '签到', command: '签到' },
  { label: '钱包', command: '钱包' },
  { label: '今日签', command: '今日签' },
  { label: '画图', command: '画图', arg: ' ' },
  { label: '小说', command: '小说' },
  { label: '猜单词', command: '猜单词' },
  { label: '炉石', command: '炉石' },
  { label: '一言', command: '一言' },
];

const BUTTONS_PER_ROW = 5;

export const systemFeature: FeatureModule = {
  id: 'system',
  async onMessage(ctx) {
    const enabled = ctx.feature.list().filter((feature) => feature.enabled);
    const enabledCommands = new Set(
      enabled.flatMap((feature) => feature.commands.map((command) => command.replace(/^\//, ''))),
    );

    // `/功能` 保留完整清单；`/帮助` 只做短说明和按钮，避免一屏几十行把按钮顶出视野。
    if (ctx.command?.name === '功能' || ctx.command?.name === 'features') {
      const lines = enabled
        .filter((feature) => feature.commands.length > 0)
        .map(
          (feature) =>
            '  ' +
            feature.commands.map((command) => '/' + command).join('  ') +
            '  ' +
            feature.name,
        );
      ctx.reply(
        '本会话已启用：\n' + (lines.length > 0 ? lines.join('\n') : '  （没有启用的功能）'),
      );
      return;
    }

    const buttons: KeyboardButton[] = SHORTCUTS.filter((shortcut) =>
      enabledCommands.has(shortcut.command),
    ).map((shortcut) => ({
      label: shortcut.label,
      command: '/' + shortcut.command + (shortcut.arg ?? ''),
      // 带参数的命令只填入输入框（用户还要补参数）；其余点了就直接发。
      enter: shortcut.arg === undefined,
    }));
    const rows: KeyboardButton[][] = [];
    for (let index = 0; index < buttons.length; index += BUTTONS_PER_ROW) {
      rows.push(buttons.slice(index, index + BUTTONS_PER_ROW));
    }

    const text = INTRO + `\n\n本会话已启用 ${enabled.length} 个功能。`;
    if (rows.length > 0) {
      replyKeyboard(text, rows);
      return;
    }
    // 没有可点的命令（例如所有功能都被关掉）：仍然回一条纯文本，不留空消息。
    replyKeyboard(text, [[{ label: '帮助', command: '/帮助', enter: true }]]);
  },
};

export default systemFeature;
