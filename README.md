# KeyBox

KeyBox 是一个用纯 Rust 和 GPUI-fast (`gpui-kit` + `gpui-component`) 实现的支持中文和英文的原生 GPU 加速桌面密码管理器。应用可离线运行，WebDAV 支持手动同步和可选自动上传。

## 在 Windows 上运行

安装 Rust MSVC 工具链和 Microsoft C++ Build Tools 的「使用 C++ 的桌面开发」工作负载（无需 Node.js 或 WebView2）。使用 PowerShell 在项目根目录运行：

```powershell
cargo run
```

构建 Release 版本可执行文件：

```powershell
cargo build --release
```

打包 Windows x64 安装器（需要 NSIS 和 Visual Studio x64 可再发行运行库）：

```powershell
./scripts/package-windows.ps1
```

可用 `-Makensis` 指定 NSIS 编译器，`-CrtDll` 指定微软可再发行目录中的 x64 `vcruntime140.dll`。产物位于 `release/<版本>/KeyBox_<版本>_x64-setup.exe`；安装与卸载均保留保险库数据。


运行测试与检查：

```powershell
cargo test --locked
cargo clippy -p keybox --no-deps --locked --all-targets -- -D warnings
```

Windows 首屏原生键盘回归（调试构建，使用临时保险库）：

```powershell
cargo build --locked
python scripts/native-input-smoke.py
```

该脚本通过系统键盘消息验证创建与已有保险库解锁，包含 Tab 和 Enter；不读取正式数据目录。

验证实际鼠标、系统键盘及画面更新：

```powershell
cargo build --release --locked --features native-acceptance
python scripts/physical-input-smoke.py
```

验收构建只在明确的测试参数下创建临时保险库；脚本先检查验收握手，防止误操作普通安装版。打包脚本会重新构建不带验收特性的正式版本。Windows 平台依赖的本地补丁及原因见 [调度补丁说明](vendor/gpui-fast-windows/KEYBOX_PATCH.md)。
迁移验收范围见 [GPUI 验收记录](docs/GPUI_ACCEPTANCE.md)。

## 使用保险库

- 首次启动时设置至少 6 个字符的主密码。建议使用更长且唯一的密码或口令；达到最小长度并不代表密码足够强。第二台设备选择「从 WebDAV 恢复已有保险库」，使用同一份远端文件和主密码。
- 「新建条目」支持登录账号、安全笔记、银行卡、身份证件、API 密钥、SSH 密钥、Wi-Fi、动态验证码及自定义条目。任意条目可添加自定义字段和标签。
- 使用分类、收藏和 `Ctrl+K` 搜索名称、账号或标签。详情中的敏感字段默认遮蔽，点击眼睛图标可查看。
- 动态验证码使用 Base32 密钥、SHA-1、六位数字和 30 秒周期。登录条目也可以添加名为「TOTP 密钥」的隐藏字段。
- 使用 `Ctrl+L` 或侧栏按钮锁定。界面连续 5 分钟无键盘或点击操作时自动锁定。复制敏感字段后，应用在 30 秒后尝试清除剪贴板。
- 在侧栏或解锁页打开「外观设置」，切换简体中文和 English，也可选择主题和列表密度。设置保存在当前设备上。
- 拖动顶栏空白处移动窗口，双击最大化或还原。右上角按钮可以最小化、最大化或关闭窗口。

## WebDAV 同步

1. 在侧栏打开「WebDAV 同步」，填写 **文件夹 URL**，例如 `https://example.com/dav/KeyBox/`，再填写用户名和密码。远端结构为 `KeyBox/vault.keybox`，整座保险库作为一份认证加密文件保存，条目名称、账号、密码和备注不会拆成明文文件。缺失的父文件夹会在首次上传时逐级创建；服务根路径必须正确，账号需要创建目录和写入权限。
2. 点击「保存设置」将地址、凭据、自动上传选项加密保存在本机。新配置默认勾选自动同步；关闭后使用「立即同步」。自动模式在条目新增、修改、删除或收藏并保存本地后约 1 秒尝试上传，离线失败不影响本地保存；应用解锁期间每 30 秒或网络恢复时重试。打开编辑或同步窗口时暂缓自动上传，关闭窗口后继续。锁定或退出后不在后台继续调度，下次解锁会重试未完成的改动。
3. 自动模式只上传，不会自动下载或选择冲突版本。远端有更新、两端同时修改、远端被删除或属于另一座保险库时，会暂停并显示提示；打开「WebDAV 同步」手动下载或选择保留版本。被替换的一份会保存为本地加密备份。分别新建的保险库即使主密码相同，也不是同一座保险库，不能直接覆盖同步。
4. 第二台设备可在解锁页选择「从 WebDAV 恢复已有保险库」。如果本机已经有保险库，可在同步窗口选择「连接已有保险库」，输入 **远端保险库的主密码** 并确认：应用先备份原本地保险库和同步设置，验证成功后切换到远端保险库，此操作不会写入远端。切换后使用远端主密码解锁。从解锁页恢复后的自动上传需在设置中手动开启。
5. 旧版已保存的单文件地址保持兼容，且自动上传默认关闭。也可以展开「旧版地址兼容」选择单文件地址。若原来的 `https://example.com/dav/keybox` 已经是一个文件，它不能同时作为文件夹使用：先按旧版文件地址恢复或连接原保险库，再将同步设置改为一个新的文件夹地址，例如 `https://example.com/dav/KeyBoxSync/`。应用不会自动删除或搬移原远端文件。
6. 「测试连接」检查目标是否存在、格式和保险库密钥是否匹配，不创建目录。上传先取得 WebDAV 独占写锁，在锁内重新核对远端完整内容，再带锁令牌写入并释放锁。服务器需要正确支持 `LOCK`、`UNLOCK` 和 `If`；不支持时停止上传。认证使用 HTTP Basic，远端连接要求有效 HTTPS 证书。
7. 同步期间仍可锁定保险库。锁定立即隐藏敏感界面；已发送的加密上传可能继续完成，但旧请求不会重新解锁保险库或覆盖新会话。下载期间若本地发生编辑，会拒绝应用旧下载并提示重试。

验收结果和复现命令见 [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md)，英文发布说明见 [docs/releases/0.1.7.md](docs/releases/0.1.7.md)。

## 数据与备份

本地保险库路径为 `%APPDATA%\zzjun4ai.keybox.desktop\vault.keybox`。可在退出应用后复制该文件作为加密备份。冲突与下载操作生成的 `local-*.keybox` 和 `remote-*.keybox` 使用对应保险库的主密码；连接另一座保险库前生成的本地备份仍使用原本地主密码，`local-settings-*.keybox` 是原同步设置的加密备份。恢复副本时，可先备份现有文件，再在退出应用后用副本替换 `vault.keybox`。保留现有 WebDAV 设置时，下次同步会根据上一次同步的版本判断是否需要确认。

从旧版升级时，如果新目录没有保险库，首次启动会从 `%APPDATA%\com.keybox.desktop` 复制加密保险库、WebDAV 设置和冲突备份，保留旧目录原文件。请先退出旧版；迁移后使用新版，避免继续在旧目录编辑产生不同版本。新目录已有保险库时不会自动覆盖它。

保险库使用 Argon2id 派生密钥和 XChaCha20-Poly1305 认证加密。条目、标签和备注都在密文中，WebDAV 凭据单独保存在本地加密设置文件 `webdav.keybox`。丢失主密码后无法解锁本地或远端备份。
