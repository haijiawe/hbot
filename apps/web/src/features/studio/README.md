# studio

> Bot 工坊（`开发` 模式）：围绕当前真实项目展示模板、角色、蓝图、评测、发布与工坊工作区。

## 关键文件

| 文件 | 做什么 |
|---|---|
| `studio-pages.tsx` | 工坊主视图与模板库/蓝图/评测/发布等 surface |
| `role-library.tsx` | 角色库、编辑人设弹窗、渠道多选与写回 |
| `studio-catalog-head.tsx` | 模板库/角色库共用的目录页头 |
| `studio-catalog.ts` | 11 张模板卡的展示目录（与 `hbot-code::TEMPLATE_IDS` 对应） |
| `code-workspace.tsx` | 工坊里的代码编辑子工作区 |

## 边界

- 只围绕 `workspaceStore.projectRoot` + manifest + files + bots；没有后端读模型的 surface 显示“未接入”，不用演示项目/假模板填空。
- 模板库和角色库是**目录/起点**，不是运行时实现；角色编辑保存到当前 Bot 的 `bots.json`，不修改模板库。
- 工坊 surface 的状态由 `setStudioSurface` 落到真实项目；UI 不直接读写磁盘。
- `studio-pages.tsx` 仍承载多个 surface（1332 行）；角色库已经拆到 `role-library.tsx`。新增 surface 应拆独立文件并在本目录补测试，不再往主文件堆。

## 测试

`studio-surfaces.test.tsx` 覆盖模板库、角色库、角色编辑弹窗、渠道多选与 surface 切换。
