## 改了什么

<!-- 一两句话说明动机与结果。 -->

## 验证

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo test --workspace --tests --no-fail-fast`
- [ ] `apps/web`: `npm run check`
- [ ] `cargo run -p xtask -- deps` / `gen --check`

## 桌面改动（改到 `hbot-desktop` / 托盘 / 单实例 / 自启 / 崩溃上报时必填）

- [ ] 本地跑过 `pwsh -File scripts/verify-desktop.ps1 -ExePath target/debug/hbot-desktop.exe`
- [ ] 托盘相关改动追加 `-IncludeTray`
- [ ] 贴出 `== 汇总 ==` 段或日志目录，说明哪些 PASS、哪些 SKIP

> 这五个脚本需要真实桌面会话，暂不挂 CI；PR 里附输出是目前唯一的人工闸门。
