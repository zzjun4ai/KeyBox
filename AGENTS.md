# AGENTS.md — zzjun4ai.keybox.desktop 开发规范

> 本文件依据 `D:\zzjun4ai\docs\rust-gpui-dev-guide` 制定，适用于 `zzjun4ai.keybox.desktop`（KeyBox）。所有 AI 编程助手在读写代码前必须遵守以下规则。

## 1. 核心技术栈（禁止擅自更换）
- **UI 框架**：`gpui-kit = { version = "1.0.0", features = ["gpui-fast", "component", "assets"] }`（聚合 `gpui-base` + `gpui-component` + `gpui-fast` 引擎）。
- **异步运行时**：`src/bridge/tokio_bridge.rs` 托管的精简 2 线程 `tokio::runtime::Runtime`。
- **数据存储**：`src/infra/paths.rs`（`directories::BaseDirs` + 字面目录名 **`zzjun4ai.keybox.desktop`**，支持 `ZZJUN4AI_APP_HOME` 与便携模式）；保险库与同步设置采用 XChaCha20-Poly1305 + Argon2id 端到端加密。
- **自动更新**：`src/infra/updater.rs`（`reqwest` `rustls-tls` + `semver` + `sha2` + `self-replace` + ETag 缓存 + 镜像前缀）。
- **错误处理与日志**：`thiserror` + `tracing` + `tracing-appender`（按日滚动日志与崩溃报告）。

## 2. GPUI Kit v1 硬性规则（防幻觉）
1. **使用现代 API**：`Entity<T>`、`WeakEntity<T>`、`Context<T>`、`Window`、`App`、`gpui_kit::init(cx)`、`gpui_kit::open_window(...)`。
   - **禁止**生成过时的 Zed GPUI v0.1 API：`View<T>`、`Model<T>`、`ViewContext<T>`、`cx.new_view`。
2. **`render()` 必须是纯函数**：严禁在 `render()` 内调用 `cx.new(...)`、磁盘 I/O 或网络请求。
3. **显式刷新**：修改影响界面的字段后必须调用 `cx.notify()`；值未变化时不要调用。
4. **Tokio 桥接**：调用异步 `reqwest` / `tokio::fs` 必须通过 `bridge::tokio_bridge::spawn_tokio(...)`，禁止直接在 GPUI `cx.spawn` 中调用。
5. **弱引用回写**：跨 `.await` 前必须 `let this = cx.entity().downgrade();`，完成后用 `this.update(cx, ...)` 更新状态。
6. **`gpui-fast` 缓存友好**：动态列表/表格行必须使用稳定业务 ID（如条目 `Uuid`）作为 `ElementId`，**严禁**使用循环索引 `idx`；有界缓存图片资源（上限 128 项）。

## 3. UI 设计规范（`zzjun4ai-flat` 现代扁平化）
1. **语义 Token 优先**：一律 `use gpui_kit::component::ActiveTheme as _;` 并通过 `cx.theme()` 读取语义 Token，禁止在业务视图中散落硬编码十六进制颜色。
2. **扁平三层表面**：`canvas`（侧栏/标题栏/状态栏） / `surface`（工作区/输入/表格） / `elevated`（Dialog/Popover/Toast）。禁止卡片套卡片与无意义重阴影。
3. **空间标尺**：间距收敛至 `2, 4, 8, 12, 16, 24, 32 px`；圆角收敛至 `4px` / `6px` / `8px`。
4. **按钮层级**：同一可见操作区最多 **1 个 `primary()`** 按钮；纯图标按钮配备清晰提示。
5. **侧栏选中态**：使用整行圆角背景填充，禁止使用 Web 风格左侧竖条指示器。
6. **统一工作台骨架**：扁平标题栏 + 侧栏导航 + 条目列表 + 详情检视器 + `24px` 底部状态栏（含 WebDAV 同步徽章与 GitHub 更新提示）。

## 4. 目录与模块边界
- `src/ui/`：只做渲染与动作派发，按 `actions.rs`、`keymap.rs`、`theme.rs`、`shell/`、`views/` 清晰拆分，单文件目标 ≤ 400 行、单函数 ≤ 80 行。
- `src/bridge/`：Tokio 2 线程运行时桥接。
- `src/infra/`：`paths.rs`、`telemetry.rs`、`updater.rs`。
- 领域与加密模块：`vault.rs`、`model.rs`、`store.rs`、`dav.rs`、`migration.rs`、`icons.rs`、`i18n.rs`。

## 5. 数据目录与安全红线
1. **禁止**使用 `directories::ProjectDirs::from(...)` 拼接应用目录；必须使用 `infra::paths::AppPaths::resolve("keybox")`，保证全平台目录名严格为 **`zzjun4ai.keybox.desktop`**。
2. 所有配置文件写入必须走原子写入（临时文件 + `sync_all` + `rename`）。
3. 严禁明文保存主密码、保险库数据或 WebDAV 密码；`vault.keybox` 与 `webdav.keybox` 保持完全向后兼容。
4. 更新下载必须校验 `SHA-256`，并通过 `self_replace::self_replace` 原子替换可执行文件。

## 6. 每次提交前的强制验证
完成修改后必须执行并确认零错误零警告：
```powershell
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
```
