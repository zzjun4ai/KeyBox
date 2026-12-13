# KeyBox

KeyBox 是一个用 Rust、Tauri 2、React 和 TypeScript 实现的中文桌面密码管理器。应用可离线运行，WebDAV 同步由用户发起。

## 在 Windows 上运行

安装 Node.js、Rust MSVC 工具链、Microsoft C++ Build Tools 的「使用 C++ 的桌面开发」工作负载和 WebView2 Runtime。Windows 构建环境见 [Tauri 官方说明](https://v2.tauri.app/start/prerequisites/)。使用 PowerShell 在项目根目录运行：

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

构建 NSIS 安装包：

```powershell
npm.cmd run tauri build
```

运行检查：

```powershell
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

## 使用保险库

- 首次启动时设置至少 6 个字符的主密码。建议使用更长且唯一的密码或口令；达到最小长度并不代表密码足够强。第二台设备选择「从 WebDAV 恢复已有保险库」，使用同一份远端文件和主密码。
- 「新建条目」支持登录账号、安全笔记、银行卡、身份证件、API 密钥、SSH 密钥、Wi-Fi、动态验证码及自定义条目。任意条目可添加自定义字段和标签。
- 使用分类、收藏和 `Ctrl+K` 搜索名称、账号或标签。详情中的敏感字段默认遮蔽，点击眼睛图标可查看。
- 动态验证码使用 Base32 密钥、SHA-1、六位数字和 30 秒周期。登录条目也可以添加名为「TOTP 密钥」的隐藏字段。
- 使用 `Ctrl+L` 或侧栏按钮锁定。界面连续 5 分钟无键盘或点击操作时自动锁定。复制敏感字段后，应用在 30 秒后尝试清除剪贴板。
- 在侧栏或解锁页打开「外观设置」，切换简体中文和 English，也可选择主题和列表密度。设置保存在当前设备上。
- 拖动顶栏空白处移动窗口，双击最大化或还原。右上角按钮可以最小化、最大化或关闭窗口。

## WebDAV 同步

1. 在侧栏打开「WebDAV 同步」，填写 **完整的文件 URL**，例如 `https://example.com/dav/keybox/vault.keybox`，再填写用户名和密码。首次上传时会逐级创建缺失的父文件夹，无需预先手动建目录；账号需要有创建目录和写入权限。服务器的 WebDAV 服务或共享根路径仍需正确配置。
2. 「测试连接」检查文件是否可读或尚未建立，不会创建目录。「立即同步」会上传本地改动或下载远端改动，并保存本次成功同步的配置。恢复和下载不会创建空目录；父路径被普通文件占用、权限不足或服务器不支持创建目录时，会明确报错。
3. 两端同时修改时，选择保留本地或远端。被替换的一份会以加密文件保存在本地。上传时客户端先取得 WebDAV 独占写锁，在锁内重新核对远端内容，再带锁令牌写入并释放锁。服务器需正确支持 `LOCK`、`UNLOCK` 和 `If` 锁令牌；不支持时会停止上传。认证使用 HTTP Basic，远端连接要求有效 HTTPS 证书。
4. 同步或测试连接期间仍可锁定保险库。锁定会立即隐藏敏感界面；已发送的加密上传可能继续完成，但旧请求不会重新解锁保险库或覆盖新会话。同步期间若本地发生编辑，会停止应用旧下载并提示重新同步。

发布包、验收结果和复现命令见 [RELEASE.md](RELEASE.md) 与 [docs/ACCEPTANCE.md](docs/ACCEPTANCE.md)。

## 数据与备份

本地保险库路径为 `%APPDATA%\zzjun4ai.keybox.desktop\vault.keybox`。可在退出应用后复制该文件作为加密备份。冲突与下载操作生成的 `local-*.keybox` 和 `remote-*.keybox` 使用同一主密码。恢复副本时，可先备份现有文件，再在退出应用后用副本替换 `vault.keybox`。保留现有 WebDAV 设置时，下次同步会根据上一次同步的版本判断是否需要确认。

从旧版升级时，如果新目录没有保险库，首次启动会从 `%APPDATA%\com.keybox.desktop` 复制加密保险库、WebDAV 设置和冲突备份，保留旧目录原文件。请先退出旧版；迁移后使用新版，避免继续在旧目录编辑产生不同版本。新目录已有保险库时不会自动覆盖它。

保险库使用 Argon2id 派生密钥和 XChaCha20-Poly1305 认证加密。条目、标签和备注都在密文中，WebDAV 凭据单独保存在本地加密设置文件 `webdav.keybox`。丢失主密码后无法解锁本地或远端备份。
