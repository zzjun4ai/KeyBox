# KeyBox 0.1.7 文件夹存储与自动上传修订验收

日期：2026-12-13（Asia/Shanghai）。沿用 0.1.7 版本号。WebDAV 默认填写文件夹 URL，远端保存为 `文件夹/vault.keybox`。沿用整库认证加密格式，未拆分或上传明文条目；本地凭据与自动上传选项保存在加密设置文件。旧版单文件设置按原地址读取，自动上传默认关闭。

| 检查 | 本次结果 |
| --- | --- |
| Rust 后端与协议测试 | 31 通过；真实 HTTPS 测试默认忽略，另行显式运行通过 |
| 浏览器交互测试（模拟 IPC） | 10 通过 |
| 真实 Tauri/WebView2 桌面及 HTTPS（独立应用标识） | 12 项通过 |
| Rust 格式、Clippy `--all-targets -- -D warnings` | 通过 |
| TypeScript、Vite、Rust Release 与 Windows NSIS 构建 | 通过，版本保持 0.1.7 |

新增回归覆盖：文件夹 URL 尾斜杠与路径编码、旧设置兼容、加密保存设置而不上传、可关闭自动上传、离线不丢本地修改及重新解锁后重试、自动模式拒绝静默下载和解决冲突、连接独立保险库前确认/密码验证/本地保险库与设置备份、下载等待期间本地编辑拒绝旧结果、锁定后迟到响应不能回填界面。连接页输入主密码时按 Enter 不会误触普通同步。

真实 HTTPS 在 TeraCLOUD 的随机 `keybox-acceptance-*` 目录中执行：自动创建 `keybox/nested/`、完整加密上传、独占锁和锁内版本检查、错误主密码拒绝、第二设备恢复与下载、两种冲突选择、过期快照拒绝覆盖、备份解密重开、自动上传与从独立本地保险库安全连接，结束后删除测试根目录。桌面验收另外验证真实 IPC 下的文件夹配置、加密凭据复用、自动上传选项持久化、条目保存/重启、锁定、TOTP 和剪贴板清理。桌面报告为本地忽略文件 `docs/acceptance/0.1.7-folder-sync/native-tests.json`。

自动上传在本地保存约 1 秒后触发，应用解锁时每 30 秒及网络恢复时重试；打开对话框时暂缓，锁定或退出后不再调度。自动模式不会下载远端更新或自动选择冲突版本，需要用户打开同步窗口处理。服务器必须正确支持 WebDAV 锁。用户正式保险库及已有远端文件未被本次验收修改。

限制：第一次桌面 HTTPS 尝试在另一服务器上于创建随机目录的 TLS 握手阶段超时，未进入文件上传；该测试目录的清理请求也超时，未能复核是否留下空目录。改用 TeraCLOUD 后通过并确认清理完成。最终 NSIS 包已构建，但本次未在用户已有正式保险库的机器上执行安装/卸载回归；桌面测试使用独立标识的调试构建。安装包仍未签名，不声称零泄露风险或所有 WebDAV 服务均兼容。

# KeyBox 0.1.7 WebDAV 父目录创建验收

日期：2026-12-13（Asia/Shanghai）。首次上传先检查父目录，从最近已有目录开始逐级创建缺失部分，再获取写锁并复核远端版本后上传。兼容实际服务器在缺少父目录时对 `LOCK` 返回 HTTP 500 的行为。上传过程中遇到 404/409 也会检查父目录后重试一次。已有文件的正常更新不新增目录探测；连接测试和恢复不会创建目录。

24 项后端测试通过（包含 7 项目录相关测试），另 1 项需凭据的真实 HTTPS 测试单独运行并通过；6 项浏览器交互测试通过；Rust 格式、Clippy `-D warnings`、前端生产构建及 Windows NSIS 打包通过。

目录测试覆盖多级缺失目录、已有目录、并发 MKCOL 返回 405 后复核、创建权限不足、不支持创建、父路径为普通文件、错误根路径、中文及空格编码、XML 命名空间与格式错误、只读操作不建目录，以及建目录期间远端出现新文件时拒绝覆盖。

真实 HTTPS 验收只手动创建随机测试根目录，客户端自动创建 `keybox/nested/` 两级目录后上传，后续第二端恢复、更新、下载、两种冲突选择、旧版本覆盖拒绝及加密备份重开均通过，最后清理随机测试目录。凭据仅传入测试进程环境变量，报告位于本地忽略目录 `docs/acceptance/webdav-parent-folders/`。本次未重跑安装升级或全套桌面验收，安装包仍未签名。

# KeyBox 0.1.6 主密码长度验收

日期：2026-12-13（Asia/Shanghai）。创建保险库的最小主密码长度调整为 6 个 Unicode 字符，中英文提示同步更新。密钥派生参数、保险库格式、已有密码解锁和密码生成器长度范围不变。

验证结果：17 项后端测试通过，1 项真实 WebDAV 测试默认忽略；6 项浏览器测试通过；Rust 格式、Clippy `-D warnings`、生产构建和 NSIS 打包通过。新增边界测试验证 5 字符拒绝、6 字符接受（包含非 ASCII 字符），并验证 6 字符和原有长密码均能加密及重开保险库。

使用独立应用标识运行真实 Tauri/WebView2 桌面验收，11 项检查通过；以 6 字符主密码创建保险库、保存条目后退出重启，错误密码被拒绝、正确密码正常解锁。报告位于本地忽略目录 `docs/acceptance/0.1.6/native-tests.json`。本次未重跑完整安装升级和真实 WebDAV 验收。安装包仍未签名。

6 个字符仅为最低允许长度；更短的主密码会降低保险库抵抗离线猜测的能力，仍建议使用长且唯一的密码或口令。

# KeyBox 0.1.5 数据目录变更验收

日期：2026-12-13（Asia/Shanghai）。当前保险库路径为 `%APPDATA%\zzjun4ai.keybox.desktop\vault.keybox`。

应用标识已改为 `zzjun4ai.keybox.desktop`。仅当新目录没有保险库时，首次启动会复制旧 `com.keybox.desktop` 目录中的加密保险库、WebDAV 设置和冲突备份，并保留旧文件。旧版持有目录锁时拒绝迁移；复制失败后可在下次启动重试。隔离测试标识不会读取正式保险库。

后端测试：16 项通过，1 项需要真实 WebDAV 凭据的测试默认忽略；新增 3 项迁移测试覆盖首次安装、保留旧数据、不覆盖新保险库、旧版运行中拒绝迁移、失败重试和隔离测试目录。Rust 格式、Clippy `-D warnings` 及完整 NSIS 构建通过。

实际安装包验收：14 项通过。从 0.1.2 安装、创建测试保险库后升级到 0.1.5，首次启动自动将原保险库复制到新目录；新旧文件的加密字节一致，旧文件保留，新路径下正确主密码解锁成功。重启、错误密码拒绝、剪贴板清理、自动锁定和卸载保留数据均通过，测试清理正常结束。报告保存在本地忽略目录 `docs/acceptance/0.1.5/native-installer-tests.json`。

以下保留 0.1.3 的历史验收记录，其结果不表示本次重跑了真实 HTTPS 服务。

# KeyBox 0.1.3 发布验收

日期：2026-12-11（Asia/Shanghai）。

环境：Windows 11 专业版，10.0.26300，x64；Rust 1.100.1；Node.js 22.23.3；npm 10.9.9。前端使用本机 Edge，桌面使用真实 Tauri/WebView2 和 Rust IPC。

## 自动测试

| 检查 | 结果 | 证据 |
| --- | --- | --- |
| TypeScript、Vite、Rust Release、NSIS | 通过 | [构建日志](acceptance/0.1.3/release-build.log) |
| Rust 测试 | 13 通过；另 1 项需显式凭据的真实服务器测试默认忽略 | [日志](acceptance/0.1.3/rust-tests.log) |
| Rust 格式和 Clippy `-D warnings` | 通过 | 使用下方命令执行 |
| 浏览器交互 | 4 通过，无跳过、失败或重试通过 | [报告](acceptance/0.1.3/browser-tests.json) |
| 最终安装包及真实桌面流程 | 14 项通过，含真实 HTTPS 同步 | [报告](acceptance/0.1.3/native-installer-tests.json) |
| 真实 HTTPS WebDAV 双端流程 | 显式运行 1 项，通过 | [日志](acceptance/0.1.3/webdav-https.log) |
| npm 漏洞审计 | 0 项 | [报告](acceptance/0.1.3/npm-audit.json) |
| RustSec 漏洞审计 | 0 项漏洞；跨平台锁文件有非 Windows 依赖提示 | [报告](acceptance/0.1.3/rust-audit.json) |

`chrono`、`proc-macro-error` 的维护提示和 `glib` 的健全性提示来自跨平台锁文件。分别执行 `cargo tree --target x86_64-pc-windows-msvc -i <包名>`，三者均不在当前 Windows 构建依赖树中。本次没有修改或声称验收 Linux/macOS 发布。

最初添加的两项回归测试在修复前分别以“网络请求持有会话锁”和“恢复失败遗留设置”失败，修复后通过。后续测试还覆盖：下载及上传等待期间锁定、重新解锁后拒绝旧请求、同步期间编辑、阻止重叠同步、两端冲突选择、加密备份重开、远端删除确认、写入失败不改变内存和原文件，以及空锁占位文件恢复。

浏览器测试专门检查：后端锁定尚未完成时立即移除已揭示的密码并阻止解锁、五分钟闲置自动锁定、锁定失败时保持遮蔽并重试，以及编辑、搜索、遮蔽和删除。该层使用模拟 IPC；下面的桌面验收使用真实 IPC。

## 最终安装包验收

测试开始前确认不存在正式保险库、既有安装记录和 KeyBox 启动项；使用独立安装目录和已知测试条目，结束后清理本次测试数据与安装记录。没有覆盖用户保险库。

1. 0.1.2 安装包静默安装。
2. 通过真实桌面 UI 创建保险库。
3. 新建条目、磁盘保存、敏感字段遮蔽和揭示。
4. 手动锁定后，后端拒绝秘密相关命令。
5. 升级到最终 0.1.3 安装包，保险库字节不变；安装的程序与 Release 程序一致，仅规范化 Tauri 打包时的固定 NSIS 类型标记。
6. 正常关闭、重启、错误密码拒绝、正确密码解锁及数据保留。
7. 密码生成器字符组及长度边界。
8. 动态验证码生成及条目删除。
9. 磁盘文件为 `KEYBOX01` 加密格式，不含已知测试密码明文。
10. 安装后的实际 Release 程序通过真实 IPC 完成 HTTPS 连接、独占写锁上传、复用加密保存的凭据及远端测试目录清理。同步设置磁盘文件为 `KEYSET01`，不包含真实账户密码明文。
11. 真实剪贴板复制及 30 秒后清理。
12. 清理线程保留后来复制的其他内容；测试结束恢复原剪贴板文本。
13. 自动锁定同时关闭后端会话。
14. 静默卸载移除程序和卸载记录，默认保留保险库。

截图：[工作区](acceptance/0.1.3/workspace.png)、[锁定界面](acceptance/0.1.3/locked.png)。

## 真实 HTTPS WebDAV

授权地址为 `https://dav.sabernas.fnos.net:443`。通过只读 `OPTIONS` 和一级 `PROPFIND` 确认共享目录为 `/WebDAV/`；所有写入只在随机命名的 `keybox-acceptance-*` 子目录中进行，不修改既有文件。凭据仅通过测试进程环境变量传递，未写入项目或报告。

已经实际观察到：有效 HTTPS 连接和 Basic 认证成功、初次加密上传成功、第二端恢复成功、文件修改会改变 ETag，但旧 `If-Match` 仍被服务器接受。这是更改上传保护方式的直接依据。

随后在单独随机目录中探测独占写锁：`LOCK` 返回 200 和令牌，不带令牌的 PUT 返回 423 且原内容不变，带令牌的 PUT 返回 201，`UNLOCK` 返回 204，测试目录删除返回 204。

新客户端使用独占锁及锁内内容复核，兼容该服务的不透明锁令牌。中途出现连接重置和本机直连解析失败，服务恢复后已完成**完整真实 HTTPS 双端复验**：创建独立测试目录、加密上传、错误主密码拒绝、第二端恢复、更新、拒绝旧版本与错误“文件不存在”快照覆盖、下载、两种冲突选择、加密备份解密重开，以及删除测试目录。见 [最终测试日志](acceptance/0.1.3/webdav-https.log)。

## 复现命令

在项目根目录运行：

```powershell
npm.cmd ci
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
npm.cmd test
npm.cmd run test:native
npm.cmd run tauri -- build --ci
```

`test:native` 用随机应用标识隔离数据。`npm.cmd run test:native -- --installer` 检查实际 0.1.2 → 0.1.3 安装升级，要求两个安装包位于 `src-tauri/target/release/bundle/nsis/`，并且本机没有正式安装、保险库和启动项，否则会停止。两种桌面测试会临时使用剪贴板。

如果为桌面测试显式设置下方三个 WebDAV 环境变量，它还会通过真实 Release IPC 验证 HTTPS 上传和加密凭据复用，并清理自己创建的远端测试目录。账户密码不会写入报告，安装验收结束后会清理本次测试保险库及加密同步设置。

真实服务器测试需先在当前 PowerShell 进程设置 `KEYBOX_ACCEPTANCE_DAV_URL`（可写父目录）、`KEYBOX_ACCEPTANCE_DAV_USER` 和 `KEYBOX_ACCEPTANCE_DAV_PASSWORD`，再运行：

```powershell
cargo test --manifest-path src-tauri/Cargo.toml --locked real_https_webdav_acceptance -- --ignored --nocapture
```

测试只操作自己创建的随机目录，结束时删除该目录。运行后从当前进程移除上述环境变量。

## 尚未完成

- 受信任 Authenticode 签名。生成自签名证书不会使发布者自动受到其他 Windows 机器信任。
- 未执行独立密码学审计、干净虚拟机及其他 Windows 版本矩阵测试；本报告结论限于上述实际环境和用例。
