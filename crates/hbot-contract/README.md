# hbot-contract

> UI 协议的唯一契约层：DTO、命令/事件定义与 TypeScript 生成器。

## 什么在这里

- `src/dto/`：`Command` / `Event` / `Response` / `ApiError` 与按域拆开的公共载荷类型。
- `src/ts/`：把 DTO 渲染成 `apps/web/src/generated/` 的 TypeScript 文件；生成入口是
  `cargo run -p xtask -- gen`。

## 边界

- **只依赖 `hbot-core`**：可以引用领域类型与 ID，不引用 `hbot-store` / `hbot-code` /
  `hbot-bot` / `hbot-rpc` 等实现 crate。
- **不放业务规则**：命令参数校验、编排、错误映射在 `hbot-rpc`；这里只描述线上形状。
- **不放手写 TS**：生成物由 `xtask gen` 产出，禁止手改。

## 上下游

- 上游：`hbot-core`。
- 下游：`hbot-rpc`（re-export 并实现 dispatch）、`xtask`（生成 TypeScript）。
