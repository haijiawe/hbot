# 25 · 世界书编辑（P7）

- 状态：已完成（2026-11-30）。
- 前置：[20-roleplay.md](20-roleplay.md)、[22-bot-ui-audit.md](22-bot-ui-audit.md)、[24-bot-run-home.md](24-bot-run-home.md)。
- 范围：世界书条目的来源、增删改、顺序、位置/深度、扫描范围与预算入口。
- 不在本批：工具声明、渠道凭据、首次角色卡向导；它们继续留在后续批次，不在这批偷跑。

## 1. 问题

当前驾驶舱只能读世界书：

- 角色卡内嵌的 `character_book.entries` 只在摘要里展示，不能增删改。
- 配置里的外挂世界书 `world` 只参与编译，UI 没有来源标识和编辑入口。
- 用户能改角色卡正文、变量、记忆和部分编译设置，但不能完成“世界书条目 CRUD → 顺序/深度/预算 → 保存并预览”的闭环。

## 2. 数据模型

### 2.1 两个来源，分别编辑

世界书实际来自两处：

1. **角色卡内嵌**：JSON 卡的 `data.character_book.entries`，或 v1 平铺卡的 `character_book.entries`。
2. **外挂世界书**：`.hbot/roleplay/<bot>.json` 的 `world` 指向的项目内 JSON，支持数组或 `{"entries":[…]}`。

读模型新增 `worldBook.sources[]`，每项包含：

- `kind`：`card` / `external`；
- `path`：项目内相对路径；
- `hash`：该文件当前哈希；
- `editable`：能否在 UI 编辑；
- `entries`：该来源的完整可编辑条目，带来源内原始下标。

两个来源同时存在时，UI 用来源切换分别编辑；保存只写当前来源，不把两层合并后写回任何一层。这样不会把角色卡条目复制进外挂文件，也不会反过来覆盖卡片。

PNG 角色卡的内嵌世界书仍可读，但不在驾驶舱改写 PNG 块；这类来源标记为不可编辑，外挂世界书仍可编辑。没有可用来源时保留原来的只读条目列表。

### 2.2 条目字段

可编辑字段覆盖引擎实际读取的部分：

- 基本：备注、主键、次级键、正文、启用、常驻。
- 触发：`selectiveLogic`、概率、大小写、整词、正则。
- 顺序：`insertionOrder`、来源内上下移动。
- 位置/深度：`before_char` / `after_char` / `at_depth` / `example_top` / `example_bottom`、`depth`、`scanDepth`、深度消息角色。
- 时间/分组：`sticky`、`cooldown`、`delay`、`group`、`groupWeight`。

条目对象里未展示的未知字段在编辑已有条目时原样保留；新增条目只写上述已知字段。

### 2.3 预算

世界书预算仍属于编译设置，不复制成第二套配置：

- `worldBudgetRatio`、`scanDepth`、`recursiveWorldInfo`、`maxRecursionSteps`、`minActivations` 继续由提示词页的编译设置保存。
- 本批把 `worldBudgetRatio` 补进编译设置表单，并在世界书页顶部显示当前预算与默认扫描深度，附“到提示词页调整”的说明。
- 不把预算写进世界书文件，避免一个值两个来源。

## 3. 写入协议

新增 `BotRoleplaySection::World`，沿用 `bot_roleplay_save` 的 `{section, patch, baseHash}`：

```json
{
  "source": "card",
  "entries": [
    { "index": 0, "comment": "灰湾港", "keys": ["港口"], "content": "港口叫灰湾。", "...": "..." },
    { "index": null, "comment": "新条目", "keys": ["钟楼"], "content": "钟楼在城北。", "...": "..." }
  ]
}
```

- `index` 是来源文件数组里的原始下标；`null` 表示新增。
- `entries` 的顺序就是保存后的文件顺序；`insertionOrder` 仍决定编译优先级。
- 未出现在 `entries` 里的已有条目即删除；UI 在保存前明确提示“保存会整体替换这一层可读条目”。
- `baseHash` 使用当前来源文件的哈希；外部修改导致哈希不一致时返回冲突，不覆盖。
- 保存前先备份目标文件到 `.hbot/backups/roleplay/<bot>/`，再原子写入。
- 卡片来源：只更新 `character_book.entries`，保留 `data`、`extensions` 和条目未知字段；写后重新 `parse_card`。
- 外挂来源：保留数组/`{entries}` 形状和根对象未知字段；写后按外挂世界书重新加载一次。
- 写后重新 `view`，返回新的 `worldBook` 与哈希。

## 4. 代码落点

- `crates/hbot-roleplay/src/world.rs`
  - 增加带原始下标的条目解析，供编辑读模型使用。
- `crates/hbot-contract/src/dto/common/roleplay.rs`
  - `BotRoleplayWorldBookView`、`BotRoleplayWorldSourceView`、`BotRoleplayWorldEntryEditView`。
  - `BotRoleplaySection::World`。
- `crates/hbot-rpc/src/app/roleplay/mod.rs`
  - `view` 填充 `worldBook`；卡片 JSON 与外挂世界书分别读取原始条目。
- `crates/hbot-rpc/src/app/roleplay/edit.rs`
  - `save_world`：来源解析、条目构造、未知字段保留、备份、校验、写入。
- `apps/web/src/features/roleplay/roleplay-cockpit.tsx`
  - 世界书页签接编辑器；无 `worldBook` 时回退只读列表。
- `apps/web/src/features/roleplay/roleplay-editors.tsx`
  - `WorldEditor`：来源切换、条目增删改、上下移动、字段校验、保存反馈。
  - 编译设置补 `worldBudgetRatio`。
- `apps/web/src/styles/roleplay.css`
  - 世界书编辑器布局，复用现有编辑/保存样式。
- `apps/web/src/features/roleplay/roleplay-cockpit.test.tsx`
  - 世界书编辑提交结构、来源切换、未知字段不由前端伪造。

## 5. 验收

- Web：`npm run typecheck`、`npm test`、`npm run build`、`npm run check:budget` 通过；测试数不低于 1029。
- Rust：`cargo fmt --check`、`cargo test -p hbot-rpc --lib roleplay`、`cargo test -p hbot-roleplay` 通过。
- 契约：`cargo run -p xtask -- gen` 生成后 `gen --check` 通过，不手改 `apps/web/src/generated/`。
- 真实桌面：
  - 角色卡内嵌世界书新增一条、改正文、改顺序、停用/删除，保存后刷新仍在；
  - 外挂世界书同样可编辑，且角色卡文件的 `character_book` 不被改动；
  - 同时存在两层时，来源切换显示各自条目，保存只写当前来源；
  - 旧哈希保存被拒绝，写前快照可恢复；
  - 1280 / 390 无横向溢出。
- 不生成示例角色、不生成示例世界书条目；空态只给新增入口。

## 6. 已知边界

- PNG 角色卡内嵌世界书只读。
- 条目级未知字段保留，但保存会把来源内未展示的无效/空正文条目视为删除；UI 会提示这是整体替换。
- 工具声明与渠道配置不在本批；世界书保存不触碰 `hbot.json` 的能力面。
- 不实现世界书跨 Bot 复用、导入导出和可视化冲突合并。

## 7. 实施结果

### 7.1 后端

- `parse_entries_indexed` 保留条目在来源数组里的原始下标；空正文条目仍被过滤，但下标不重排。
- 读模型同时返回角色卡内嵌和外挂世界书两个来源；PNG 卡只跳过卡片来源，外挂来源仍可读。
- `save_world` 按来源分别写：卡片只替换 `character_book.entries`，保留 `data`、`extensions` 与条目未知字段；外挂保留数组或 `{entries:[…]}` 形状与根未知字段。
- 写前快照、旧哈希冲突拒绝、来源合法性校验均已覆盖。落盘沿用现有 snake_case 世界书字段名（`insertion_order`、`secondary_keys` 等），UI 读回兼容。
- 单元测试覆盖：卡片未知字段保留、外挂保存不改卡片、旧哈希/未知来源拒绝。

### 7.2 前端

- `WorldEditor` 支持来源切换、条目新增/删除/上下移动、正文/主键/次级键、启用/常驻、位置/深度/扫描深度、插入顺序、概率、触发逻辑、深度角色、sticky/cooldown/delay、group/权重、大小写/整词/正则。
- 保存前校验正文非空、非常驻条目主键非空、整数范围和位置/角色枚举；保存后从 `result.view.worldBook` 重新同步行和哈希。
- 世界书页签使用宽主列并隐藏右侧项目边界 aside；页头摘要会在宽布局下改为上下堆叠，避免 20px 标题被四张指标卡挤成两行。
- 编译设置补“世界书预算（%）”，提交为 `world_budget_ratio`；世界书页顶部显示当前预算、默认扫描深度和调整入口。

### 7.3 验收

- Rust：`cargo fmt --check` 通过；`cargo test -p hbot-roleplay` 68 passed；`cargo test -p hbot-rpc --lib roleplay` 36 passed。
- 契约：`cargo run -p xtask -- gen --check` 通过，146 个生成文件一致，3 个示例的 `hbot.d.ts` 一致。
- Web：`npm run check` 通过；`npm run test` 91 个文件 / 1030 用例通过；首屏 JS 395991 B（预算 400000 B）、gzip 126541 B（预算 130000 B）、CSS 59279 B（预算 60000 B）。
- 真实桌面（`project-desktop`，Bot `验收 Bot`）：
  - 角色卡内嵌新增“验收世界书”，更新正文、`insertion_order=20`、停用；重启桌面后只读模型仍显示“停用 / order 20 / before_char / depth 4”。
  - 外挂世界书新增“验收外挂条目”，更新正文、`position=at_depth`、`depth=7`；重启后仍为“at_depth / depth 7 / order 10”。
  - 角色卡与外挂各新增一条临时条目再删除，条目数 2 → 1，原验收条目保留；每次保存均产生写前快照。
  - 卡片 `data.extensions` 与 `character_book` 所在结构保留；外挂 `{entries:[…]}` 形状保留。
  - 1280：主列 562px、编辑器 524px、页面 `scrollWidth=1280`，无横向溢出。390：编辑器 314px、项目头 350/350、页面 380/380，无横向溢出。
