# Icon Manager — 第五阶段需求：v1.0 公开发布准备、图标瘦身与免费热升级

> 版本：v1.0  
> 状态：2026-11-30 已定稿压缩方案（方案 B）与正式 Bundle Identifier（`com.iconmanager.desktop`）。实施进度见 `docs/TASKS-PHASE5.md`，仓库地址后续提供前暂用占位符  
> 产品平台：macOS（Apple Silicon 为主，支持扩展 Universal 通用包）  
> 技术方案：沿用 Tauri 2 + React + TypeScript + Rust  
> 前置：`docs/PRD.md`（MVP）、`docs/PRD-PHASE3.md`（已验收）、`docs/PRD-PHASE4.md`（2026-11-30 已验收）  
> 任务：`docs/TASKS-PHASE5.md`

本阶段围绕「把当前已验收版本正式打包为可公开发布到 GitHub 的 **v1.0** 第一版」展开，重点解决 4 件事：① 压缩内置 PNG 图标大幅缩小 `.dmg` 下载体积；② 规范 v1.0 发版元数据、开源协议与 `.dmg` 打包产物；③ 在免费无 Apple 付费签名条件下实现**应用内检查更新 + 双保险热升级**；④ 补充 GitHub Releases 自动化构建工作流与清晰的安装升级说明。

---

## 0. 安全与联网边界修订（重要）

经用户 2026-11-30 明确需求授权，对 `AGENTS.md` §5.1「无网络访问」约束作如下**严格受控、最小范围**的阶段补充：

1. **唯一定向联网入口**：仅在用户**主动点击「检查更新」或「下载并安装更新」**时，应用向配置文件写死的 GitHub Releases 静态清单地址（`latest.json`）及对应安装包资产发起只读 HTTPS 请求。
2. **禁止项保持不变**：
   - 严禁后台自动静默检查、定时轮询或遥测统计；
   - 严禁上传任何用户应用列表、本机信息、配置内容或片段数据；
   - 严禁申请辅助功能、屏幕录制、自动化、完全磁盘访问或后台通知权限，不使用 `sudo` 或 LaunchAgent。
3. **无签名升级免责约束**：热升级仅依靠 Tauri 免费 Ed25519 签名验证与内置下载替换；若遇只读 `.dmg` 挂载运行、App Translocation 隔离、写权限不足或 Gatekeeper 提示，界面必须优雅降级并引导用户前往 GitHub Releases 页面手动下载 `.dmg` 覆盖安装，严禁绕过系统安全机制。

---

## 1. 内置图标无损/高保真瘦身（P5-01）

### 1.1 现状问题

- `src-tauri/resources/builtin-icons/` 内共有 **74 张内置 PNG**，均为 `1024×1024` 8-bit RGBA 原图，单张 `1.0～1.3 MB`，资源目录总计 **76 MB**（而 Rust 应用本体仅 `4.4 MB`），导致完整安装包约 **82 MB**。

### 1.2 压缩方案定稿

经用户于 2026-11-30 审阅预览报告（Artifact `icon_compression_preview.md`）并授权选用最合适方案，**正式定稿采用方案 B**（以下基于仓库现存 74 张总计 `75.56 MiB` 实测）：

- **方案 B（已定稿）：`512×512` + 256 色高精度量化 PNG（`FASTOCTREE` + `FLOYDSTEINBERG`）** — 224px 与 64px Dock 对比均无肉眼可见画质差异；74 张总体积降至 **`3.62 MiB`**（降幅 **95.2%**，打包后整包约 **`8 MiB`**），大幅提升 GitHub 下载与应用内热升级速度。
- 备选参考：方案 A（`512×512` 无损真彩，`21.34 MiB` / -71.8%）；方案 C（`1024×1024` 256 色量化，`11.23 MiB` / -85.1%）。

### 1.3 落地约束

- 必须保持子目录结构、文件命名与总数量（`74` 张）完全不变，保证 `src-tauri/src/builtin.rs` 关联关系与全部单元测试直接通过。
- 压缩前后不得损失 PNG Alpha 透明通道，不得引入杂色底边。

---

## 2. v1.0 发版元数据、开源规范与 `.dmg` 打包配置（P5-02）

- **版本号统一**：将 `package.json`、`src-tauri/Cargo.toml`、`src-tauri/tauri.conf.json` 统一升至 `1.0.0`。
- **Bundle Identifier 定稿（`com.iconmanager.desktop`）**：
  - 按标准 macOS 应用规范定稿为 **`com.iconmanager.desktop`**（消除 Tauri 构建时 `.app` 后缀警告，且不暴露个人代号/邮箱）。
  - 在 `P5-02` 实施时同步更新以下 4 处源码定义及相关单测：`src-tauri/tauri.conf.json`、`src-tauri/src/catalog.rs::SELF_BUNDLE_ID`、`src-tauri/src/model.rs`、`src-tauri/src/builtin.rs`；同时在启动初始化时提供**一次性非破坏性配置迁移**（仅当 `~/Library/Application Support/com.iconmanager.desktop/config.json` 尚不存在且旧开发目录 `com.iconmanager.app` 存在时复制一份配置与图标目录，保留旧数据不删除）。
- **开源元信息与协议**：
  - 确认 `package.json` 与 `src-tauri/Cargo.toml` 中的作者字段展示方式（是否去除个人邮箱）；
  - 在仓库根目录补充 `LICENSE`（与 `package.json` 一致，采用 `MIT`）。
- **`.dmg` 与更新产物脚本**：
  - 在 `package.json` 新增或完善：
    - `build:local`：本地 ad-hoc 签名打包 `.app`（保留快速验证体验）；
    - `build:dmg`：生成带 ad-hoc 签名的 `.dmg` 安装镜像及（在配置私钥时）更新包产物；
  - 在 `src-tauri/tauri.conf.json` 中开启 `bundle.createUpdaterArtifacts: true`（为第 3 节接入检查更新做准备）。

---

## 3. 免费版应用内检查更新与双保险热升级（P5-03）

### 3.1 技术选型与签名机制

- 使用 Tauri 2 官方插件 **`tauri-plugin-updater`** + **`tauri-plugin-process`** 对接 GitHub Releases，**完全免费、无需 Apple Developer ID 付费证书**：
  - **更新完整性校验**：使用免费的 Tauri Ed25519 密钥对（`pnpm tauri signer generate`）签名 `.app.tar.gz`，客户端通过内置在 `tauri.conf.json` 的公钥校验下载包防篡改；**私钥严禁提交至 Git 仓库**，仅托管于 GitHub Actions Secret 或发布者本机环境变量。
  - **macOS 应用签名**：继续使用免费的 ad-hoc 签名（`signingIdentity: "-"`）；后续若购买 Apple Developer ID 证书并配置签名/公证环境变量，现有更新代码**无需修改**即可自动升级为无系统警告的无缝更新。

### 3.2 后端与最小权限设计

- `src-tauri/src/lib.rs`：注册 `tauri_plugin_updater::Builder::new().build()` 与 `tauri_plugin_process::init()`。
- `src-tauri/capabilities/dock.json`：仅新增最小必要权限（`updater:default`、`process:allow-restart`），不开放全局 `shell:allow-open` 或任意网络请求权限。
- 新增受控 Tauri Command `open_release_page`：在 Rust 侧校验写死且不可被前端篡改的 `https://github.com/<GITHUB_OWNER>/<GITHUB_REPO>/releases` 常量，仅通过 `NSWorkspace::sharedWorkspace().openURL(...)` 在默认浏览器打开发布页，用于兜底跳转下载 `.dmg`。

### 3.3 前端交互（「通用设置」集成）

- 新增独立 Hook `src/hooks/useAppUpdater.ts` 与链接常量模块 `src/utils/releaseLinks.ts`。
- 在 `src/DockSettings.tsx` 的 **「通用设置」** 最下方追加紧凑的 **「版本与更新」** 卡片：
  1. 显示当前版本号（通过 `getVersion()` 读取 `1.0.0`）与「检查更新」按钮（仅用户主动点击触发）。
  2. 状态反馈：
     - `checking`：显示正在检查；
     - `up-to-date`：提示「当前已是最新版本」；
     - `available`：展示新版本号、发布日期与更新说明（若无网络或请求失败则给出清晰提示，同时附「前往 GitHub Releases」按钮）；
     - 发现新版本后同时提供两枚操作按钮（双保险）：
       - 主按钮 **「下载并安装更新」**：显示下载百分比进度，安装完成后提示「立即重启应用更新」（调用受控 `relaunch`）；
       - 辅助/兜底按钮 **「前往 GitHub 下载 .dmg」**：触发 `open_release_page` 跳转发布页手动拖入「应用程序」覆盖替换（所有已有图标、配置与片段均完整保留）。
  3. 当热升级下载、签名校验或覆写过程因只读 `.dmg`、下载目录隔离（App Translocation）或权限失败时，界面友好提示原因，并突出显示「前往 GitHub 下载 .dmg」和安装指引。

---

## 4. GitHub Releases 自动发布与用户文档（P5-04）

### 4.1 GitHub Actions 工作流（`.github/workflows/release.yml`）

- 触发方式：推送版本标签（如 `v1.0.0`）或手动 `workflow_dispatch`。
- 构建环境：`macos-latest`，执行前端检查、Rust 测试与 `tauri-apps/tauri-action`（或 `pnpm tauri build`）：
  - 自动使用仓库内置变量 `${{ github.repository }}` 发布到对应 GitHub Releases（无需硬编码仓库地址）；
  - 读取仓库 Secrets 中的 `TAURI_SIGNING_PRIVATE_KEY`（及可选密码 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`）生成 `.dmg`、`.app.tar.gz`、`.sig` 与统一的 `latest.json`（含平台与更新日志）并附在 Release 附件中；
  - 默认支持 Apple Silicon（`aarch64-apple-darwin`），并留好同时构建 Intel（`x86_64-apple-darwin`）或 Universal（`universal-apple-darwin`）的配置位；
  - 预留可选 Apple Developer ID 签名/公证环境变量注释位，日后零改代码即可开启。

### 4.2 用户向 `README.md`

- 使用简明中英双语或清晰中文说明：
  - 核心功能亮点与截图说明；
  - 从 GitHub Releases 下载 `.dmg` 并拖入「应用程序」安装步骤；
  - **无 Apple 付费签名首次打开指引**：若 macOS 提示“无法验证开发者 / 已损坏”，说明原因并在终端执行 `xattr -cr "/Applications/Icon Manager.app"`（或系统隐私与安全性中「仍要打开」）；
  - **升级与数据保留说明**：用户配置保存在 `~/Library/Application Support/...`，无论是应用内热升级还是下载新 `.dmg` 覆盖「应用程序」，均无需卸载、不丢失任何图标和片段；并如实说明免费版升级后可能需要重新点击一次「App 管理」弹窗授权；
  - **隐私与零敏感权限声明**：明确列出不使用辅助功能/屏幕录制/完全磁盘访问、不后台监听、不上传数据。

---

## 5. GitHub 地址与密钥替换清单（交付后随时替换指南）

真实 GitHub 仓库地址 **`MrGuang123/icon-manager`** 与 Tauri 更新公钥（Key ID `92F6B9737CC57F76`）均已写入代码与文档配置；仓库侧替换清单已全部完成，仅待用户在 GitHub 仓库后台填入对应的 `TAURI_SIGNING_PRIVATE_KEY` Secret：

| 序号 | 文件 / 后台位置 | 替换字段或常量 | 当前状态 |
| --- | --- | --- | --- |
| 1 | `src-tauri/tauri.conf.json` | `plugins.updater.endpoints` 与 `plugins.updater.pubkey` | `endpoints` 已写入 `MrGuang123/icon-manager`；`pubkey` 已填入 Ed25519 公钥（Key ID `92F6B9737CC57F76`） |
| 2 | Rust 侧发布页链接模块（`src-tauri/src/updater.rs`） | `GITHUB_RELEASES_URL` | 已写入 `https://github.com/MrGuang123/icon-manager/releases` |
| 3 | 前端链接常量模块（`src/utils/releaseLinks.ts`） | `GITHUB_RELEASES_URL` | 已写入 `https://github.com/MrGuang123/icon-manager/releases` |
| 4 | `README.md`（已在 `P5-04` 补齐） | 下载链接与 Releases 指引 | 已写入 `MrGuang123/icon-manager` 下载、安装与 `xattr -cr` 说明 |
| 5 | GitHub 仓库后台 `Settings → Secrets and variables → Actions` | Secret：`TAURI_SIGNING_PRIVATE_KEY`（及可选 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`） | 待发布者本地执行 `pnpm tauri signer generate` 后将私钥内容填入仓库 Secret（**切勿提交到仓库**）。`.github/workflows/release.yml` 自动读取 `${{ github.repository }}` |

---

## 6. 验收标准

1. **打包体积与画质**：74 张内置图标完成压缩且实机与桌面观感满意，`.dmg` 体积相比 v0.1（~82 MB）大幅降低，`builtin` 单测通过。
2. **`.dmg` 安装与元数据**：挂载 `.dmg` 拖入「应用程序」可独立运行（必要时按 README 指引清除隔离属性后正常运行），版本号展示为 `1.0.0`，覆盖旧版后原有应用列表、自定义图标与片段数据 100% 保留。
3. **检查更新与双保险**：在「通用设置」点击「检查更新」能正确比对 GitHub Releases 中的 `latest.json`；发现新版时支持一键下载安装重启，且「前往 GitHub 下载 .dmg」及失败降级指引全部可用；未点击时不发出任何网络请求。
4. **安全与隐私回归**：`Info.plist` 仅含 `NSAppBundlesUsageDescription`，二进制仍无任何 `killall`、`lsregister`、`osascript`、`LaunchAgents` 等禁止字符串，全流程不触发额外敏感权限请求。
