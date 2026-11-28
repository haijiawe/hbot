# 模板资源

`crates/hbot-code/src/manifest.rs` 通过 `include_str!` 读取这里的文件，生成新项目。

- `main/`：11 个模板各自的 `src/main.ts` 起始代码；文件名与 `TEMPLATE_IDS` 对应（`node.ts` 是 `node` 的默认分支）。
- `chat/kb.ts`、`community/rules.ts`、`workflow/flow.ts`：模板的额外源文件。
- `project/AGENTS.md`：普通项目与模板共用的项目约定。
- `main/default.ts`：非模板 `scaffold` 的默认入口。

新增模板时同时改 `TEMPLATE_IDS`、`template_manifest_skeleton` 的能力声明、`template_agents_skeleton` 的说明和 `apps/web` 的模板卡；不要把这些源码再塞回 `manifest.rs`。
