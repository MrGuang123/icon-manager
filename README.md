# Icon Manager

一款轻量、简洁、本地优先的 macOS 应用图标管理与桌面效率工具。

它提供一个可悬浮在普通桌面与原生全屏应用上方的自有程序坞（横条 / 立体阴阳悬浮球），让你在不修改目标应用内部资源与签名的前提下管理和切换自定义图标，并附带低打扰专注钟与常用纯本地程序员效率微工具。

---

## 核心特性

### 1. 自有程序坞与立体阴阳悬浮球

- **两种切换形态**：
  - **横条程序坞**：类似系统 Dock，支持边缘拖拽定位、图标悬停放大、拖拽排序、运行状态指示及未运行启动跳动；
  - **立体阴阳悬浮球**：常驻桌面的旋转阴阳球，点击原地旋转缩放展开双层星盘圆环（内置「浑天星盘 / 深空星海 / 经典墨盘」三种风格），右键或 `Control + 左键` 呼出完整快捷菜单。
- **全屏空间可见（默认开启）**：基于原生 `NSPanel`（`NonactivatingPanel`）叠加在原生全屏应用空间上方，可在「通用设置」随时切换恢复系统 Dock / `Cmd+Tab` 图标模式。

### 2. 轻量应用图标管理

- 支持添加任意 `.app` 应用、管理每个应用的多个自定义 PNG / ICNS 图标，**Icon Manager 自身**与**访达（Finder）**均已默认内置接入（访达默认展示系统原图标，选中自定义图标后在自有程序坞与圆环生效；程序坞/圆环右键访达支持「新建访达窗口」）；
- 点击「应用」或「全部应用」时通过 macOS 原生 `NSWorkspace.setIcon` 写入 Finder 图标，「恢复」可一键清除自定义图标；
- 内置 **81 张**精简优化图标素材（涵盖 访达（Finder）、ChatGPT、Claude、DeepSeek、Cursor、Antigravity、iTerm2、kitty、herdr、微信及 Icon Manager 自身），新增对应应用时自动加入。

### 3. 阴阳球专注钟与开发效率工具

- **极简专注钟 / 护眼提醒**：外缘采用与进度弧等宽的墨绿底环 + 单色暖金弧 + 头部彩色半透明闪烁小光圈，支持 `25 / 45 / 60` 分钟预设及 `1～180` 分钟自定义、暂停/恢复及温和护眼提醒（未开启时零后台轮询）；
- **按键环绕（显示按键）**：可在「通用设置」或阴阳球右键菜单按需开启（仅在悬浮球收起态下显示，横条程序坞模式不显示），伴随轻量微星环绕与按键星芒动效，支持 5 套持久化配色预设（流金星银 / 青玉琉璃 / 霜雪星冰 / 绯霞鎏金 / 星渊极光）、智能区分 `Shift` 大写字符与快捷键、以及在圆环展开时按键自动收起。仅申请 macOS 只读「输入监控」权限，遇密码安全输入自动静默，绝不写入日志或磁盘。[功能需求与验收状态](docs/PRD-KEYSTROKE-ORBIT.md) · [优化记录](docs/OPTIMIZATION-KEY-ORBIT.md)
- **效率工具抽屉**（纯本地计算，绝不联网或执行 Shell）：
  - **时间戳与日期互转**（秒 / 毫秒、本地 / UTC / ISO 8601）；
  - **编解码与格式化**（JSON 美化压缩与定位纠错、完整 UTF-8 Base64/Base64URL、URL 编解码、JWT Header/Payload 本地只读解码）；
  - **常用命令 / Prompt 片段本**（本地增删改搜与一键复制，绝不接入任何命令执行）；
  - **UUID v4 批量生成 & HEX/RGB/HSL 颜色互转**。

---

## 下载与安装

1. 前往 [**GitHub Releases**](https://github.com/MrGuang123/icon-manager/releases) 下载最新版本的 `.dmg` 安装镜像（默认提供 Apple Silicon `aarch64` 安装包，推荐 macOS 12 及以上版本）。
2. 双击挂载 `.dmg` 后，将 `Icon Manager.app` 拖入「应用程序（Applications）」文件夹。

### 免费无签名首次打开说明

本项目当前以免费开源方式分发（使用 ad-hoc 本地签名，尚未购买 Apple Developer ID 进行付费公证）。拖入「应用程序」后首次打开如遇到 macOS 提示 **“无法验证开发者”** 或 **“已损坏，无法打开”**，任选以下一种方式处理一次即可永久正常使用：

- **推荐（终端一条命令清除下载隔离标记）**：
  ```bash
  xattr -cr "/Applications/Icon Manager.app"
  ```
- **或系统界面放行**：打开「系统设置 → 隐私与安全性」，在底部找到被拦截提示点击「仍要打开」。

---

## 升级与本地数据保留

所有应用列表、导入的图标副本、片段本和界面设置均独立保存在本机数据目录，**不在 `.app` 安装包内部**：

- **数据目录**：`~/Library/Application Support/com.iconmanager.desktop/`（包含 `config.json` 与 `icons/`）
- 从早期本地开发版（`com.iconmanager.app`）升级时，请先完全退出旧版，再打开新版即可自动无损复制原有配置、图标与片段（旧目录完整保留不删除）。

提供两种升级方式，**均无需卸载重装，不会丢失任何已有配置**：

1. **应用内检查更新与热升级**：右键阴阳球 →「通用设置」→ 底部「版本与更新」→ 点击「检查更新」，发现新版本后可直接点击「下载并安装更新」并在完成后重启生效；
2. **手动下载 `.dmg` 覆盖升级**：若遇到只读镜像运行、隔离路径限制或系统拦截，点击同区域的「前往 GitHub 下载 .dmg」，挂载后拖入「应用程序」选择「替换」即可。

> [!NOTE]
> 由于免费版使用 ad-hoc 签名，每次重新打包后的代码签名哈希会变化：
> - 升级重启后首次修改其他应用图标时，macOS 可能会再次弹窗请求确认一次「App 管理」权限；
> - 若启用了「显示按键」，跨版本升级后如遇「输入监控」仍显示未授权，请在 **系统设置 → 隐私与安全性 → 输入监控** 中选中旧的 `Icon Manager` 点 `-` 移除，再点 `+` 重新添加新版并重启应用。

---

## 隐私与最小权限声明

- **默认零监控、按需只读**：未开启「显示按键」时零弹窗、零事件监听；仅在用户主动开启后请求 macOS 只读「输入监控（`CGEventTapOptionListenOnly`）」用于实时绘制按键，遇到系统密码框或安全输入自动静默，所有按键仅在内存瞬时流转，绝不写入磁盘或上传；未主动触发时零自动化请求，仅在用户主动右键访达点击「新建访达窗口」时由 macOS 按需请求针对访达的自动化权限（`NSAppleEventsUsageDescription`）；仍**绝不请求**辅助功能、屏幕录制、完全磁盘访问或开机后台守护。
- **不破坏系统**：不读取、不改写或重启系统 Dock 固定项，不修改任何目标应用包内部资源与代码签名。
- **纯本地与受控联网**：所有开发微工具、专注计时和图标读写均在本地运行；**仅在您主动点击「检查更新」或下载更新时**向本仓库 GitHub Releases 发起只读 HTTPS 请求，绝无后台静默轮询，不收集或上传任何本机或应用数据。

---

## 本地开发与构建

需要 macOS、Xcode Command Line Tools、Rust（推荐 `1.91+`）、Node.js（`24+`）与 `pnpm`：

```bash
pnpm install
pnpm tauri dev          # 启动开发调试模式
pnpm build              # 前端 TypeScript 检查与 Vite 构建
```

运行全套静态检查与单元测试：

```bash
pnpm exec tsc --noEmit
node --experimental-strip-types src/dock-layout.test.ts
node --experimental-strip-types src/key-orbit-layout.test.ts
node --experimental-strip-types src/utils/focusTimer.test.ts
node --experimental-strip-types src/utils/devTools.test.ts
node --experimental-strip-types src/utils/updaterState.test.ts
cargo test --manifest-path src-tauri/Cargo.toml --lib
cargo clippy --manifest-path src-tauri/Cargo.toml --lib
```

本地打包：

```bash
pnpm build:local        # 输出本地 ad-hoc .app 至 src-tauri/target/release/bundle/macos/
pnpm build:dmg          # 输出 .dmg 至 src-tauri/target/release/bundle/dmg/（含环境变量私钥时同步产出签名更新包）
```

### GitHub Releases 自动发版配置（维护者）

自动化发布工作流位于 [`.github/workflows/release.yml`](.github/workflows/release.yml)：

1. 本地生成一次免费的 Tauri Ed25519 密钥对（私钥仅存于本机与 GitHub Secrets，切勿提交到仓库）：
   ```bash
   pnpm tauri signer generate -w ~/.tauri/icon-manager-updater.key
   ```
2. 将公钥字符串填入 [`src-tauri/tauri.conf.json`](src-tauri/tauri.conf.json) 的 `plugins.updater.pubkey`。
3. 在仓库 `Settings → Secrets and variables → Actions` 新增 Secret：`TAURI_SIGNING_PRIVATE_KEY`（如设置了密码同时添加 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`）。
4. 推送版本标签（如 `git tag v1.0.0 && git push origin v1.0.0`）或在 Actions 页面手动触发工作流，即可自动生成 `.dmg`、`.app.tar.gz`、`.sig` 与 `latest.json` 并附到 Release。

---

## 目录结构

```text
.github/workflows/release.yml   GitHub Releases 自动校验与打包工作流
scripts/build-local.mjs         本地 .app 测试构建脚本（支持可选本机签名身份）
scripts/build-dmg.mjs           本地/CI .dmg 与更新包构建脚本
src/                            前端（React 19 + TypeScript + Vite）
  Dock.tsx                      程序坞主窗、悬浮球圆环与右键菜单响应
  DockSettings.tsx              三标签同窗面板（图标设置 / 效率工具 / 通用设置）
  DeveloperTools.tsx            专注钟控制与 4 项纯本地开发微工具
  KeyOrbit.tsx                  悬浮球按键环绕浮层、5 套配色与 3D 遮挡动画
  key-orbit-themes.ts           按键环绕 5 套调色主题预设定义
  IconSettings.tsx              应用列表与图标管理路由
  pages/                        AppListPage 与 AppEditorPage
  components/                   YinYangBall、RingStarfield、DockMenu 等 UI 组件
  hooks/                        useAppUpdater、useFocusTimer、useDockApps、拖拽/排序 Hook
  utils/                        focusTimer、devTools、updaterState、releaseLinks 及单测
src-tauri/src/                  Rust 后端（Tauri 2 + objc2-app-kit）
  dock_window.rs                NSPanel 全屏叠加窗口、原生右键菜单与几何计算
  key_orbit_window.rs           按键环绕原生浮层控制、状态同步与贴边裁切
  key_orbit_input.rs            macOS CGEventTap(ListenOnly) 只读键盘监听与安全静默
  dock_apps.rs                  运行状态监听、打开与退出控制
  catalog.rs                    应用与自身图标托管、批量应用与恢复
  icon.rs                       图标解码、预览与 NSWorkspace 调用
  updater.rs                    本地只读更新状态与受控 GitHub Releases 跳转
  snippets.rs                   纯文本片段本受控 CRUD 命令
  storage.rs / model.rs         Schema v1 原子读写、旧目录无损迁移与校验
  builtin.rs                    Bundle ID 与内置图标目录受控映射
  thumbnail.rs                  256px 缩略图生成与白边清理
src-tauri/resources/builtin-icons/  74 张内置精简 PNG 图标素材
docs/                           需求基线、任务进度与协作规范（含 AGENTS.md）
```

## 文档与开源协议

开发协作请优先阅读 [`AGENTS.md`](AGENTS.md) 中的安全边界与单轮执行规范：

- Phase 1～2：[`docs/PRD.md`](docs/PRD.md)、[`docs/TASKS.md`](docs/TASKS.md)
- Phase 3：[`docs/PRD-PHASE3.md`](docs/PRD-PHASE3.md)、[`docs/TASKS-PHASE3.md`](docs/TASKS-PHASE3.md)
- Phase 4：[`docs/PRD-PHASE4.md`](docs/PRD-PHASE4.md)、[`docs/TASKS-PHASE4.md`](docs/TASKS-PHASE4.md)
- Phase 5（v1.0 发版）：[`docs/PRD-PHASE5.md`](docs/PRD-PHASE5.md)、[`docs/TASKS-PHASE5.md`](docs/TASKS-PHASE5.md)

基于 [`LICENSE`](LICENSE)（MIT License）开源。
