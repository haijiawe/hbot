# features/explorer

> 文件树与项目视图。

## 职责

极小的一层：把 `workspaceStore` 的目录树渲染成可展开的列表，点击即打开文件。

## 入口与文件

| 文件 | 做什么 |
|---|---|
| `explorer-view.tsx` | 视图容器（空状态、刷新、新建 / 重命名 / 删除入口与弹窗） |
| `file-tree.tsx` | 递归树节点、展开目录、选中态 |

## 数据来源

| 来源 | 用途 |
|---|---|
| `stores/workspace-store.ts` | 树、标签/缓冲区、当前文件 |
| `lib/file-api.ts` | `file.create` / `file.rename` / `file.delete`（wire `file_create` / `file_rename` / `file_delete`） |

## 约定

- 树里不显示 `.git/` 与 `.hbot/`（路径守卫在 Rust 侧也拒）。
- 删除默认移进 `.hbot/trash`；永久删除必须二次确认，且同样走 Rust 路径守卫。UI 只对文件开放删除，核心 API 也支持目录。
- 新建不覆盖：目标已存在时核心报 `-32003`，UI 原样展示。
- 重命名成功后同步标签/缓冲区（`workspaceStore.renameTab`），不留幽灵标签。

## 测试

`explorer-view.test.tsx` 覆盖新建、重命名、移入回收站、永久删除二次确认；`file-api.test.ts` 覆盖路径预检与默认落点。
