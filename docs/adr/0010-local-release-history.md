# ADR-0010 · 本地版本化发布：可核对、可回滚，但不推送远端

- 状态：**Accepted**（2026-11-26）
- 相关：[ADR-0009](0009-release-domain-deferred.md)（被本 ADR 取代的“MVP 不做发布”部分）、[ADR-0008](0008-botdeck-single-shell.md)（单壳与工坊）
- 取代：ADR-0009 的“不提供发布或回滚按钮”部分；ADR-0009 对远端发布服务的否决仍然成立。
- **2026-11-27 补记**：用户随后明确要求“远端部署”，本 ADR 的**本地版本库**部分不变；
  新增的 `release_deploy` 只是把已核对过的本地版本按 `hbot.deploy/v1` 推给一个目标 URL，
  不改变制品生成与回滚口径，也不代表目标端已运行。边界见
  [`docs/16-runtime-plugins-process-and-deploy.md`](../16-runtime-plugins-process-and-deploy.md) §3。

---

## 1. 背景

BotDeck 的 StudioProject 有「发布」面。ADR-0009 曾把整个发布域推迟，理由是当时只有“复制项目到本地快照目录”这一种低成本实现，而快照没有版本、回滚与分发语义，容易让用户误以为已经上线。

但“完全不提供发布”也有代价：工坊的发布面只能做自检，用户无法在应用内冻结一个可核对、可回滚的版本。用户要求把剩余缺口补齐，并明确接受 **不接远端** 的 MVP 口径。

## 2. 决策

**新增“本地版本化发布”这一窄域，不接远端、不做渠道/灰度/签名/托管。**

### 2.1 制品与目录

- 版本目录：`<data_dir>/releases/<project-key>/vN/`，其中 `project-key` 是规范化项目根的 blake3 前 16 位，避免把绝对路径直接变成目录名。
- 每个版本包含：
  - `files/`：项目源文件快照；
  - `release.json`：`version` / `createdAt` / `artifactHash` / `manifestHash` / `fileCount` / `sizeBytes` / `botsHash` / `botsCount`。
- `artifactHash` 覆盖每个文件的相对路径与字节，按路径排序后计算 blake3；`manifestHash` 单独覆盖 `hbot.json`；`botsHash` 是发布时 Bot 登记身份（`id` / `name` / `platform`）的 blake3，只用于核对配置版本，不读 `bots.json` 原始字节，也不覆盖 token / clientSecret / url / appId / limits。
- 版本号扫描现有目录取 `max + 1`，不做删除/复用。

### 2.2 什么进制品，什么不进

进：`hbot.json`、`src/**`、测试、README、`hbot.d.ts`、`tsconfig.json` 等项目源文件。

不进：

- `bots.json`：含 token / clientSecret，发布包不应成为第二份凭据副本；回滚也不动项目现有配置。只在 `release.json` 记 `botsHash` / `botsCount`，指纹只覆盖 `id` / `name` / `platform` 的登记身份，用于核对“这一版源码对应哪份 Bot 登记”。
- `.env` / `.env.*`、`*.pem` / `*.key`、`.npmrc` / `.netrc`；
- `*.db` / `*.sqlite*` / `*.log` / `*.tmp`；
- `.git` / `.hbot` / `node_modules` / `target` / `dist` / `build` / 依赖与缓存目录。

制品上限：10,000 个文件、64 MiB；超过时明确失败，不截断、不静默跳过。

### 2.3 发布前置

- 当前项目已打开；
- `hbot.json` 可解析；
- 清单入口文件存在；
- `bots.json` 至少登记一个 Bot；
- **没有运行中的 Bot**：避免复制到半个文件；
- 源文件非空。

### 2.4 回滚前置

- 当前项目已打开；
- **没有运行中的 Bot**：避免旧 isolate 继续使用旧代码；
- 版本存在；
- 重算 `files/` 的 `artifactHash` 与 `release.json` 一致；不一致拒绝覆盖；
- 只写回制品里的文件，不删除制品之外的文件；`bots.json` 保持原样。

### 2.5 读模型与界面

- `Command::StudioProject` 聚合项目根 / 文件数 / 清单摘要 / Bot 摘要 + 运行态；
- `Command::ReleasePublish` / `ReleaseList` / `ReleaseRollback` 返回 `ReleaseView`；
- 工坊发布面显示“发布与本地版本”，列出本地版本、文件数、大小、哈希前缀、Bot 登记条数与登记指纹前缀（`id` / `name` / `platform`，不含凭据），提供发布与回滚按钮；运行中禁用并写明原因；
- 不显示“已上线 / 渠道 / 灰度 / 远端 URL”等不存在的信息。

## 3. 备选方案与否决理由

| 方案 | 否决理由 |
|---|---|
| 接远端制品仓库 / 发布服务 | 需要服务端、存储、鉴权、签名与运维；当前没有需求与资源，用户也明确先不远程 |
| 只复制到临时目录、不写版本记录 | 没有版本号、哈希与回滚目标，无法核对；仍是“假发布” |
| 把 `bots.json` 一起打进制品 | 复制凭据，扩大泄露面；发布包不是部署包 |
| 发布时自动停 Bot | 隐式打断线上运行；必须由用户显式停机 |
| 回滚时删除制品外文件 | 会误删用户新建文件；只覆盖，不清理 |

## 4. 后果

### 正面

- 用户可以在应用内冻结一个可核对、可回滚的本地版本，不再只有自检清单。
- 哈希校验让“制品被改动/损坏”变成显式冲突，而不是静默覆盖。
- 不推送远端，安全与运维边界仍然很小。

### 代价与约束

- 制品不是开箱可跑的部署包：不含 `bots.json` / 密钥，恢复运行需要用户自己保留配置；`botsHash` 只覆盖登记身份，能核对配置版本但不能替代配置本身。
- 回滚只覆盖制品内文件，不删除新增文件；项目可能回到“旧源码 + 新文件”的混合态。
- 没有渠道、灰度、签名、远端审计；这些仍属于未来域。
- 版本目录在应用数据区，换机器/清数据不会自动迁移。

## 5. 重新评估的触发条件

1. 需要把版本交付到远端运行环境，且明确目标平台与凭据模型；
2. 需要渠道 / 灰度 / 签名 / 多人审批与审计；
3. 需要发布包自带配置并能在干净机器直接运行。

满足任一条件时新开 ADR，不在本 ADR 上叠“半套远端发布”。

## 6. 验收锚点

- `crates/hbot-rpc/src/app/releases.rs` 的发布/列表/回滚与哈希校验；
- `crates/hbot-rpc/tests/releases.rs` 覆盖 `studio_project`、`v1/v2`、无 `bots.json` 但记录指纹、篡改拒绝、运行中拒绝、无 Bot 拒绝；
- `apps/web/src/features/studio/studio-pages.tsx` 的 `ReleaseSurface` 显示真实版本列表与发布/回滚按钮；
- `docs/13-botdeck-gap-audit.md` 不再把发布写成“明确不做”。
