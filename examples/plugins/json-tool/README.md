# 可选 Node 插件示例

这是 `hbot.plugin/v1` 的 `node` 传输示例：插件入口是 `index.mjs`，由宿主通过
`CommandRunner` 启动**用户环境里的 `node`** 执行；宿主自身不依赖 Node。

使用方式：

1. 把本目录复制到项目的 `.hbot/plugin-catalog/json-tool/`；
2. 在 Bot 详情「插件」页签点安装；
3. 在项目的 `.hbot/agent.json` 里设置 Node 程序（**不要**把 `node` 放进
   `allowedPrograms`，那是 `run_command` 的白名单）：

```json
{
  "pluginNode": "node"
}
```

也可以用环境变量 `HBOT_PLUGIN_NODE=node`（或 node 的绝对路径）。`pluginNode` 与
`allowedPrograms` 是两条独立授权：放行插件不等于让 Agent 能直接跑 `node -e`。

4. 在插件页签用 `{"text":"{\"a\":1}"}` 试跑 `json.pretty`。

注意：Node 插件能读写文件、访问网络、起子进程，不是 QuickJS 沙箱；最低沙箱档是
`danger`，只在明确需要 Node 生态时启用。不需要 Node 的工具应优先用 `command`
或 `http` 传输。
