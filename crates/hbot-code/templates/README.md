# 模板资源

`crates/hbot-code/src/manifest.rs` 通过 `include_str!` 读取这里的文件，生成新项目。

- `main/`：11 个模板各自的 `src/main.ts` 起始代码；文件名与 `TEMPLATE_IDS` 对应（`node.ts` 是 `node` 的默认分支）。`main/basic.ts` 是所有模板、preset 和 blank 项目共用的基础命令实现。
- `presets/`：20 个 Bot 类型 preset 的组合元数据（`community-admin` / `community-fun` / `community-moderator` / `support-kb` / `utility-query` / `game-economy` / `game-community` / `feed-push` / `ai-companion` / `workflow-approval` / `commerce-sales` / `hr-helpdesk` / `it-helpdesk` / `education-tutor` / `booking-desk` / `content-creator` / `crm-desk` / `recruiting-desk` / `live-ops` / `voice-agent`）；只写基础模板、bundle、能力、人设与默认配置，不复制源码。
- `bundles/`：preset 的功能包清单（`features` + `always`），按 id 引用 `features/`；生成时只复制选中的目录。
- `features/`：`community` 模板附带的功能包示例（`system` / ... / `aiimage`），共 88 个，每个目录一份 `feature.json` + `index.ts`。preset 专属的 `basic` / `admin` / `support` / `tools` / `shop` / `feed` / `companion` / `moderation` / `kb` / `ticket` / `devtools` / `quest` / `memory` / `workflow` / `commerce` / `team` / `study` / `booking` / `content` / `crm` / `recruiting` / `liveops` / `voice` 也在这里，但由 `starter_feature_files()` 单独列出，不混进 `community` 全量清单。`basic` 是平台基线，`scaffold_preset` 会把它自动注入所有 preset，bundle 不需要重复声明；`features/basic/index.ts` 只负责把 `main/basic.ts` 接到功能包路由。
- `chat/kb.ts`、`workflow/flow.ts`、`main/basic.ts`：模板的额外源文件。
- `project/AGENTS.md`：普通项目与模板共用的项目约定。
- `main/default.ts`：非模板 `scaffold` 的默认入口。

新增模板时同时改 `TEMPLATE_IDS`、`template_manifest_skeleton` 的能力声明、`template_agents_skeleton` 的说明和 `apps/web` 的模板卡；不要把这些源码再塞回 `manifest.rs`。新增 preset 时改 `PRESET_IDS`、`PRESET_SOURCES`、`presets/<id>.json`、`bundles/<id>.json` 和 `apps/web/src/lib/project-presets.ts`，并跑 `pnpm vitest run src/lib/project-presets.test.ts`（会读 JSON 逐项比对，文案漂移即失败）；preset 专属功能包还要登记到 `starter_feature_files()`。
