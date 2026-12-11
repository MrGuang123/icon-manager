# Icon Manager — AI 开发任务拆解与执行规范

> 版本：v1.0  
> 状态：进行中  
> 需求来源：`PRD.md`  
> 适用工具：Cursor / Codex / 其他 Coding Agent  
> 核心规则：按任务执行、验证后完成、阶段验收、禁止越界

## 1. 文档目的

本文件用于指导 AI Coding Agent 完成 Icon Manager 项目的开发。

本项目分为两个阶段：

- Phase 1：POC 技术可行性验证。
- Phase 2：MVP 完整应用开发。

AI 必须优先保证功能正确和安全，再考虑 UI 完善和功能扩展。

**不得跳过 POC，不得在 POC 未验收时提前开发 MVP。**

## 2. AI 工作规则

### 2.1 开始执行前

每次开始新的开发任务，必须：

1. 阅读 `PRD.md`。
2. 阅读本文件 `TASKS.md`。
3. 检查当前仓库的实际代码和 Git 状态。
4. 确认已完成任务和当前阶段。
5. 识别尚未完成、前置条件已满足的第一个任务。
6. 检查任务范围与依赖。
7. 仅执行当前任务。

不得仅凭聊天历史判断进度。

### 2.2 每次只执行一个任务

用户输入：

`开始下一步开发`

表示：

- 重新读取项目文档。
- 检查代码与最新任务状态。
- 找到当前阶段第一个可以执行的未完成任务。
- 只完成该任务。
- 完成测试和文档更新后停止。

不表示允许 AI 自动执行整个阶段。

### 2.3 禁止行为

未经用户明确授权，不得：

- 跨越阶段门禁。
- 同时完成多个独立任务。
- 增加 PRD 未定义的功能。
- 引入数据库、后台服务或自动更新机制。
- 请求管理员权限。
- 使用 `sudo`。
- 修改目标 App 的内部资源或签名。
- 绕过 macOS 文件权限、SIP 或 TCC。
- 使用任意 Shell 命令处理前端传入的路径。
- 删除非本项目的数据。
- 读取、修改或重置系统 Dock 固定项，重启 Dock 或执行 Dock 诊断。
- 自动提交 Git Commit 或 Push。
- 自动安装到系统目录。
- 为解决构建问题擅自更换技术框架。

遇到重大技术阻碍，必须记录实际错误、已验证的原因和可选方案。

### 2.4 完成任务的要求

一项任务只有同时满足以下条件，才能标记为完成：

- 实现符合当前任务范围。
- 代码检查和适用测试通过。
- 没有已知阻断性错误。
- 实际修改与测试结果已总结。
- 本文档中的对应任务状态已更新。

需要用户实际操作才能验证的部分，应标记为「待人工验收」，不得假称测试通过。

### 2.5 标准任务输出

每次完成任务后，输出：

**任务 ID / 名称**

**本次实现**

- 修改了哪些文件。
- 实现了哪些功能。

**测试结果**

- 执行了哪些命令。
- 哪些测试通过。
- 哪些需要人工验证。

**风险和限制**

- 遗留问题。
- 技术风险。

**下一步**

- 下一个任务 ID。
- 是否需要人工验收。

## 3. 技术基线

### 3.1 选型

- Tauri 2
- React
- TypeScript
- Vite
- pnpm
- Tailwind CSS
- shadcn/ui（按需）
- Rust
- objc2-app-kit
- 本地 JSON 文件

优先使用 React 原生状态。仅在跨组件状态复杂度有实际需求时引入 Zustand。

不使用 Monorepo。

### 3.2 分层原则

前端负责：

- 页面与组件。
- 用户交互。
- 预览和状态提示。
- 调用受控 Tauri Command。

Rust 负责：

- 应用与图片的实际文件校验。
- 原生图标操作。
- 数据存储。
- 路径与权限安全。
- 批量操作。

前端不得持有任意系统文件操作能力。

### 3.3 原生 API

优先验证：

`NSWorkspace.setIcon(_:forFile:options:)`

Rust 可采用 `objc2-app-kit` 提供的绑定实现。

具体依赖版本、特性开关和初始化方式以安装时的官方 API 为准，不得凭记忆编造调用参数。

图标修改应串行执行，不能同时从多个线程调用设置图标 API。

### 3.4 推荐仓库结构

```text
icon-manager/
├── PRD.md
├── TASKS.md
├── package.json
├── pnpm-lock.yaml
├── src/
│   ├── app/
│   ├── pages/
│   │   ├── AppListPage.tsx
│   │   └── AppEditorPage.tsx
│   ├── components/
│   ├── services/
│   ├── hooks/
│   ├── types/
│   └── App.tsx
├── src-tauri/
│   ├── capabilities/
│   ├── src/
│   │   ├── commands/
│   │   ├── services/
│   │   ├── models/
│   │   ├── storage/
│   │   └── lib.rs
│   ├── Cargo.toml
│   └── tauri.conf.json
└── ...
```

这是目标结构，不要求在初始化时创建所有空目录。

优先简单实现，避免没有必要的架构抽象。

---

# Phase 1 — POC 技术验证

## P0-01：初始化 Tauri 项目

**状态：** [x] 已完成

**目标：** 创建可运行的原生 macOS 桌面应用。

任务：

- [x] 使用 Tauri 2 官方脚手架创建项目。
- [x] 选择 React + TypeScript。
- [x] 使用 pnpm。
- [x] 配置基础应用名称和 Bundle Identifier。
- [x] 验证 Rust 和前端构建链。
- [x] 运行桌面窗口。
- [x] 保留默认简洁 UI，不提前开发完整页面。

可参考命令：

`pnpm create tauri-app`

随后根据实际生成的项目使用：

`pnpm install`

`pnpm tauri dev`

验收：

- [x] 开发窗口正常启动。
- [x] 前端页面正常渲染。
- [x] Rust 后端正常启动。
- [x] 无阻断性构建错误。

依赖：无。

验证记录（2026-11-11）：

- `create-tauri-app` 4.8.0，模板 `react-ts`，包管理器 `pnpm`，Tauri 2。
- 应用名称 `Icon Manager`，Bundle Identifier `com.iconmanager.app`。
- `pnpm install` 成功。
- `pnpm build`（`tsc && vite build`）成功。
- `cargo check` 成功。直接使用本机 `~/.cargo/config.toml` 时，清华 git 索引停在 `Updating tuna index` 且无数据；本次检查通过临时 sparse 源完成，未修改全局 Cargo 配置。
- `pnpm tauri dev`：Vite 在 `http://localhost:1420/` 就绪，Rust 开发构建完成并启动 `icon-manager` 进程。页面标题为 Icon Manager，默认模板界面未改。
- 启动日志有一条 macOS 输入法提示 `IMKCFRunLoopWakeUpReliable`，进程未退出，不作为阻断错误。
- 未截取窗口画面。WebView 内的像素级渲染未单独取证。

## P0-02：选择 App 和 PNG 图片

**状态：** [x] 已完成

**目标：** 实现最小文件选择界面。

任务：

- [x] 添加选择 `.app` 的按钮。
- [x] 使用适合 macOS 应用包的文件选择方式。
- [x] 添加选择 PNG 的按钮。
- [x] 显示路径和文件信息。
- [x] 显示 PNG 预览。
- [x] 处理取消选择与文件不存在场景。

注意：macOS `.app` 本质上是目录型应用包，不能假设普通文件过滤器一定能正确选择；必要时使用目录选择并验证 `.app` 结构。

验收：

- [x] 可以选中真实 `.app`。用户已选中 `/Applications/kitty.app`。
- [x] 可以选中真实 PNG。用户已选中 `kitty3.png`，预览为 1024 × 1024、1.2 MB。
- [x] 取消选择不会报错。取消时不修改已有选择；用户完成选择时未报告对话框错误。
- [x] 非法路径不能直接进入后续操作。

依赖：P0-01。

验证记录（2026-11-11）：

- `.app` 使用 Tauri Dialog 的文件选择，扩展名过滤为 `app`，默认目录 `/Applications`。rfd 在 macOS 上把包当作文件而不是目录，因此没有用目录选择。Rust 会再检查路径以 `.app` 结尾、是目录，且包含 `Contents/Info.plist`。
- PNG 只在扩展名、普通文件、8 MB 以内和 PNG 文件头都通过后，才返回预览数据。
- 前端没有文件系统权限，只有 `dialog:allow-open`。已移除脚手架里未再使用的 opener 插件。
- `pnpm exec tsc --noEmit` 通过。
- `cargo test` 通过，8 个测试，包含真实系统 App、项目 PNG、符号链接、缺失路径、非法路径和不可读 PNG。
- `pnpm tauri dev` 已启动。
- 2026-11-11 用户确认文件和应用都可以选择，并提供界面截图：应用为 kitty，路径 `/Applications/kitty.app`；PNG 为 `kitty3.png`，路径 `/Users/ytg/Downloads/应用图标/kitty/kitty3.png`，大小 1.2 MB，尺寸 1024 × 1024，预览正常。

## P0-03：实现 Rust 原生图标替换能力

**状态：** [x] 已完成

**目标：** 完成 POC 的关键技术验证。

任务：

- [x] 添加必需的 macOS 原生 Rust 依赖。
- [x] 实现图片读取和解码。
- [x] 实现 App 路径校验。
- [x] 调用 `NSWorkspace.setIcon` 对应的 Rust API。
- [x] 将执行结果返回前端。
- [x] 在 UI 添加「替换图标」按钮。
- [x] 操作期间禁用重复提交。
- [x] 处理原生 API 返回失败的情况。

POC 可以接收用户本次通过文件选择器选择的目标路径，但必须在 Rust 中再次校验。不得实现一个面向任意文件的通用修改接口。

建议返回结构：

- `success`
- `code`
- `message`

推荐错误类型：

- `INVALID_APP`
- `INVALID_IMAGE`
- `TARGET_NOT_FOUND`
- `PERMISSION_DENIED`
- `NATIVE_API_FAILED`
- `UNKNOWN_ERROR`

错误码应根据实际可判断的信息设置。原生 API 如果只返回布尔失败，不得凭空认定失败一定由某一种权限造成。

验收：

- [x] 前端可以成功调用 Rust Command。用户已在界面上执行替换，Finder 图标已更新。
- [x] 原生调用能够执行。临时 `.app` 上的 `NSWorkspace.setIcon` 返回成功。
- [x] 成功与失败都能得到结构化结果。
- [x] 无 `sudo` 或任意 Shell 执行。
- [x] Rust 编译与基础测试通过。

依赖：P0-02。

验证记录（2026-11-11）：

- 依赖：`objc2` 0.6.5、`objc2-app-kit` 0.3.2、`objc2-foundation` 0.3.2、`dispatch2` 0.3.1。
- 替换前重新校验应用包和 PNG。解码使用 `NSImage::initWithData`，设置使用 `NSWorkspace::setIcon:forFile:options:`，options 为空。
- 调用串行执行，并派发到主线程。`setIcon` 返回 `false` 时记为 `NATIVE_API_FAILED`，不推测权限原因。
- `cargo test` 通过，10 项。其中临时 App 替换成功，且 `Contents/Info.plist` 未被修改。非法应用和伪 PNG 分别返回 `TARGET_NOT_FOUND`、`INVALID_IMAGE`。
- `pnpm exec tsc --noEmit` 通过。
- 开发窗口已重新编译并启动。用户随后在真实应用上执行替换：Finder 图标已更新，已经在 Dock 中的图标未更新。详细观察记在 P0-04。

## P0-04：实际设备验证

**状态：** [ ] 进行中，尚待其余人工观察

**目标：** 判断方案能否在真实 macOS 环境工作。

测试内容：

- [x] 用普通、当前用户可写的测试 App 替换图标。用户已对先前选中的 `/Applications/kitty.app` 执行替换。
- [x] 检查 Finder 图标。用户确认 Finder 已更新。
- [x] 检查 Dock 显示。替换后已经在 Dock 中的图标没有更新；退出并重新打开 kitty 后 Dock 图标有变化。
- [x] 关闭并重新打开目标 App，观察图标。退出并重新打开 kitty 后，Dock 图标已更新。
- [ ] 测试一个权限受限的 App。用户决定暂时不做。
- [ ] 检查系统是否申请 App 管理权限。尚未观察。
- [ ] 验证拒绝权限或文件不可写时的结果。用户决定暂时不做。
- [x] 验证不会修改目标 App 内部代码和签名。见下方 2026-11-11 签名核对。
- [ ] 记录 macOS 版本、开发运行方式和观察结果。

权限受限 App 只需证明安全失败，不要求强行修改成功。

如果开发模式和正式打包行为不同，应记录差异。

验收：

- [x] 至少一个普通 App 替换成功。kitty.app 的 Finder 图标已更新。
- [ ] 至少一个失败场景可以合理处理。
- [x] 记录 Dock 缓存表现。替换后 Finder 已更新，已经在 Dock 中的图标未更新；退出并重新打开 kitty 后 Dock 图标有变化。
- [ ] 无权限绕过行为。
- [ ] 用户人工确认技术方案可行。

依赖：P0-03。

观察记录（2026-11-11）：

- 系统：macOS 27.0（Build 26A428），arm64。运行方式为 `pnpm tauri dev`。
- 目标为先前选中的 `/Applications/kitty.app`，图标为 `kitty3.png`。
- `NSWorkspace.setIcon` 之后，Finder 中的图标已更新。
- 已经固定或显示在 Dock 中的该应用图标当时没有更新。退出并重新打开 kitty 后，Dock 图标有变化。本次没有重启 Dock，也没有修改 Dock 配置。
- 权限受限 App、拒绝权限和「App 管理」授权提示，用户决定暂时不做，遇到后再处理。失败场景因此仍未验证。
- 签名核对（只读，目标 `/Applications/kitty.app`）：
  - `Contents/MacOS/kitty` 与 `Contents/Info.plist` 的修改时间仍是 2024-12-16，和 Developer ID 签名时间戳一致。应用包内没有最近 1 天被修改的文件。
  - `codesign --verify` 与 `codesign --verify --deep` 通过，结果为 valid on disk，并满足 Designated Requirement。主程序单独校验同样通过。
  - `spctl --assess` 结果为 accepted，来源是 Notarized Developer ID，签名者仍是 Kovid Goyal（NTY7FVCEKP）。
  - `codesign --verify --strict` 失败，原因是应用包根目录上的 `com.apple.FinderInfo`。这是自定义图标写入的 Finder 标记，不是重签，也不是改写 `Contents` 里的程序。包根目录另有隐藏的 `Icon` 文件，修改时间是 2026-01-13。

## Gate 1 — 阶段一完成确认

**状态：** [x] 通过。用户于 2026-11-11 确认进入 Phase 2。权限受限应用的失败处理按用户决定延后，遇到再解决。

必须全部满足：

- [x] P0-01 至 P0-03 完成。P0-04 的成功替换、Finder、Dock 和签名已记录；权限受限测试延后。
- [x] 原生替换技术已经真实验证。
- [ ] 已知系统权限边界。权限受限场景尚未测试，按用户决定延后。
- [x] 已知 Dock 显示行为。
- [x] 用户明确同意进入 Phase 2。

如果图标替换失败，应先分析原因并在 POC 范围内修复，不能通过开发更多界面绕过验证。

**在 Gate 1 通过之前，AI 必须停止，不允许开始 M1-01。**

---

# Phase 2 — MVP 完整功能开发

## M1-01：整理项目结构和基础 UI

**状态：** [x] 已完成

任务：

- [x] 整理 React 页面与组件目录。
- [x] 引入 Tailwind CSS。
- [x] 按需配置 shadcn/ui。当前两个页面使用自定义极客风格，没有引入 shadcn 组件。
- [x] 创建深色主题。按用户要求使用暗色背景、渐变和立体按钮/卡片。
- [x] 创建应用列表页面。
- [x] 创建新增/编辑页面。
- [x] 实现两个页面间导航。
- [x] 建立 TypeScript 类型定义。

暂不连接实际数据。

验收：

- [x] 两个页面可切换。
- [x] 页面布局正常。
- [x] 没有新增第三个业务页面。
- [x] 构建通过。

依赖：Gate 1。

验证记录（2026-11-11）：

- Tailwind CSS 4.3.5，通过 `@tailwindcss/vite` 接入。
- 页面为 `src/pages/AppListPage.tsx` 与 `src/pages/AppEditorPage.tsx`。基础类型在 `src/types/models.ts`。
- 列表中的 kitty 只是界面预览，没有读取或写入本地配置。恢复、应用、全部应用、刷新 Dock 和保存均为禁用，避免假装已经生效。
- `pnpm build`（含 `tsc`）通过。
- 在浏览器中确认：列表页可见；点击「新增应用」进入新增页；点击「编辑」进入编辑页并显示预览路径。
- 2026-11-11 用户反馈点击「取消」没有返回列表。原因是卡片倾斜和按钮立体阴影导致看到的位置与可点击区域不一致。已去掉会错位的倾斜层，并把按钮厚度放进按钮本身。复查时，取消按钮中心和底部都能点到按钮，点击后回到列表。

## M1-02：应用与图标数据模型

**状态：** [x] 已完成

任务：

- [x] 定义 AppEntry 类型。
- [x] 定义 IconEntry 类型。
- [x] 定义持久化配置结构。
- [x] 定义 `schemaVersion`。
- [x] 定义操作结果类型。
- [x] 区分 selectedIconId 与 lastAppliedIconId。
- [x] 设计唯一 ID。
- [x] 定义配置校验和基本迁移策略。

验收：

- [x] 数据模型满足 PRD。
- [x] 不依赖前端状态完成数据安全校验。
- [x] 具有基础单元测试。

依赖：M1-01。

验证记录（2026-11-11）：

- Rust 模型在 `src-tauri/src/model.rs`。校验包括 UUID、绝对 `.app` 路径、安全 PNG 文件名、时间格式、重复 ID 和重复应用路径。
- `selectedIconId` 与 `lastAppliedIconId` 可以不同，但都必须指向该应用已有图标。
- 缺少 `schemaVersion` 时按版本 1 迁移。更高版本直接返回错误，不会变成空配置。损坏的 JSON 也只返回错误。
- `cargo test model::` 通过，5 项。尚未接入文件读写。

## M1-03：本地配置与图标存储

**状态：** [x] 已完成

任务：

- [x] 获取 Tauri 的应用数据目录。
- [x] 创建图标存储目录。
- [x] 实现 JSON 读取。
- [x] 实现 JSON 原子写入。
- [x] 实现图标文件导入。
- [x] 验证图片真实格式及可解码性。
- [x] 为图片生成安全文件名。
- [x] 实现托管图片的删除。
- [x] 配置损坏时保留原文件并返回错误。
- [x] 编写存储层单元测试。

禁止：

- 将任意前端传入的相对路径拼接为可写系统路径。
- 删除本项目数据目录以外的文件。
- 因单条记录异常就静默清空完整配置。

验收：

- [x] 图标导入后独立于原始文件路径。
- [x] 应用重启后配置不丢失。
- [x] 异常 JSON 不会被直接覆盖。
- [x] 基础测试通过。

依赖：M1-02。

验证记录（2026-11-11）：

- 存储实现在 `src-tauri/src/storage.rs`。正式运行时通过 Tauri `app_data_dir()` 取得数据目录；测试使用临时目录。
- 图标复制为 `icons/<uuid>.png`。删除原始文件后，托管副本仍在。
- 配置用临时文件写入后再替换。重新打开同一个目录可以读回相同配置。
- 损坏的 `config.json` 读取失败，并且后续保存不会覆盖原文件。
- 删除只接受数据目录内的普通 UUID PNG。`../`、绝对路径和指向外部文件的符号链接都不会删除外部文件。
- `cargo test` 通过，19 项。界面保存按钮尚未连接，这一步留到 M1-04。

## M1-04：新增和编辑应用

**状态：** [x] 已完成

任务：

- [x] 创建应用选择区域。
- [x] 读取 App 名称和 Bundle Identifier。
- [x] 创建 PNG 导入区域。
- [x] 支持多图标预览。
- [x] 实现新增配置。
- [x] 实现编辑配置。
- [x] 实现重复路径检测。
- [x] 实现路径重新定位。
- [x] 支持删除图标和管理记录。
- [x] 保存成功后返回应用列表。

验收：

- [x] 可以添加一个 App 和多张图标。
- [x] 可以编辑已添加的 App。
- [x] 保存后没有自动修改系统图标。
- [x] 可以删除管理记录。
- [x] 数据重启后仍存在。

依赖：M1-03。

验证记录（2026-11-11）：

- 新增和编辑在 `src-tauri/src/catalog.rs`。保存只写配置和托管 PNG，不调用 `setIcon`，`lastAppliedIconId` 保持为空。
- 应用名称优先读 `CFBundleDisplayName`，否则读 `CFBundleName`。同时读取 Bundle Identifier。
- 重复的绝对路径返回 `DUPLICATE_APP`。编辑时可以重新选择应用路径。
- 删除整条记录会在配置保存成功后删除对应托管图片。编辑时去掉的图标同样只在保存成功后删除。
- `cargo test catalog::` 通过：创建两张图标、拒绝重复路径、改名并重新定位、删除记录后文件不再存在。重新打开存储目录后数据仍在。
- `pnpm exec tsc --noEmit` 通过。
- 列表已改为读取已保存记录。恢复、应用、全部应用、刷新 Dock 仍禁用。手风琴展开留到 M1-05。

## M1-05：应用列表和手风琴

**状态：** [x] 已完成

任务：

- [x] 显示已管理应用。
- [x] 显示应用图标与名称。
- [x] 实现手风琴展开/收起。
- [x] 每个应用展示全部自定义图标。
- [x] 实现图标选中状态。
- [x] 实现添加图标入口。
- [x] 实现恢复、应用按钮。
- [x] 实现编辑和删除入口。
- [x] 实现空列表状态。
- [x] 实现基本键盘交互。

按钮可先连接模拟操作状态，不得伪装成真实系统替换成功。

验收：

- [x] 列表与用户草图结构一致。
- [x] 同时最多展开一个应用。
- [x] 点击图片仅选择，不立即替换。
- [x] 可以选择多个 Logo 中的一个。
- [x] 页面与本地配置同步。

依赖：M1-04。

验证记录（2026-11-11）：

- 同一时间只保留一个 `expandedId`。展开按钮支持键盘，按 Escape 收起。
- 点击图标调用 `select_managed_icon`，只更新 `selectedIconId`。`lastAppliedIconId` 不变，也不调用 `setIcon`。
- 「应用」和「恢复」会提示尚未连接系统操作，不会显示替换成功。
- 行首图标优先用上次应用成功的记录；没有记录时用当前选中图标，并说明它不代表系统当前图标。
- `cargo test catalog::` 通过。选中第二张图标并再添加一张后，重新打开存储，选中状态仍在，且没有成功应用记录。
- `pnpm exec tsc --noEmit` 通过。

## M1-06：集成单个图标应用

**状态：** [x] 已完成

任务：

- [x] 复用 POC 的原生设置能力。
- [x] 将操作接口改为使用已保存 App 的内部 ID。
- [x] 后端根据 ID 查找并校验目标路径。
- [x] 从受控目录加载选中的图标。
- [x] 实现「应用」按钮。
- [x] 处理成功、失败和加载状态。
- [x] 成功后更新 lastApplied 信息。
- [x] 防止重复执行。
- [x] 处理目标应用移动或权限变化。

验收：

- [x] 单个应用可以真实修改图标。临时 App 上 `setIcon` 成功，且 `Contents/Info.plist` 未变。
- [x] 失败时不记录成功。目标 App 不存在时 `lastAppliedIconId` 仍为空。
- [x] 不能通过前端直接指定未登记的任意目标路径。命令只接收已保存应用的 ID。
- [x] 无提权行为。
- [x] 单元测试通过。窗口里对用户自己的应用再点一次「应用」，仍需看 Finder 是否变化。

依赖：M1-05。

验证记录（2026-11-11）：

- 已移除按任意路径调用的 `apply_icon` 命令。新命令是 `apply_managed_icon`，只接收应用 ID。
- 后端重新检查 `.app`，并从 `icons/<uuid>.png` 读取当前选中图标。成功后才写入 `lastAppliedIconId` 和 `lastAppliedAt`。
- 原生调用仍由互斥锁串行执行。按钮在执行时显示「正在应用…」，并禁用其他应用的应用按钮。
- `cargo test` 通过，22 项。其中：目标消失时不记录成功；恢复目标后替换成功并记下上次应用；未知 ID 返回 `TARGET_NOT_FOUND`。
- `pnpm exec tsc --noEmit` 通过。
- 「恢复」仍只提示尚未连接。

用户反馈排查（2026-11-12，待用户验证）：

- 用户对 Zed 点击应用时，`setIcon` 返回 `false`；系统接口未提供失败原因，不能判定为某一种权限问题。
- 登记目标为 `/Applications/Zed.app`，目录属于当前用户。使用同一张已保存 PNG 对临时目录中的 Zed 副本调用 `NSWorkspace.setIcon` 返回 `true`；这不能证明真实目标可写或排除 macOS App 管理限制。
- 应用和恢复的原生失败提示增加检查目标写入权限与系统「App 管理」的建议；未绕过权限，也未修改真实 Zed。`cargo test catalog::tests::applying_by_saved_id_records_success_only_after_native_call` 通过。
- 待用户检查 Icon Manager 的 App 管理授权并重试；如果仍失败，需要继续调查实际系统权限和进程身份，不能标记该问题已解决。
- 后续排查：用户反馈 App 管理列表中没有 Icon Manager。开发可执行文件只有链接器临时签名且未绑定 Info.plist；不能由此断定失败原因。已增加 `NSAppBundlesUsageDescription`，说明仅在用户手动操作时修改所选应用图标。
- `pnpm tauri build --bundles app` 和 `plutil -lint src-tauri/Info.plist` 通过；生成的测试包包含用途说明。对该本地测试包进行 ad hoc 签名后 `codesign --verify` 通过，签名绑定 `com.iconmanager.app` 与 Info.plist；并非开发者签名或公证。待用户退出开发版、从 Finder 打开测试包，对 Zed 重试并观察授权通知与结果。没有修改真实 Zed 或更改系统授权。
- 用户随后确认测试包出现授权通知，授权后 Zed 图标应用成功。新增 `pnpm build:local` 用于构建带 ad hoc 签名的本地测试包；临时签名在重新构建后可能需要重新授权。

## M1-07：恢复默认图标

**状态：** [x] 已完成

任务：

- [x] 实现 Rust 端清除自定义图标方法。
- [x] 调用原生 API 的空图标参数。
- [x] 实现确认提示。
- [x] 处理权限失败。
- [x] 更新最近操作记录或状态。
- [x] 保留图标库数据。
- [x] 加入人工验证步骤。

验收：

- [x] 普通 App 可恢复默认图标。临时 App 上 `setIcon` 空图标参数返回成功。
- [x] 自定义 PNG 仍然保留。
- [x] 失败有明确提示。目标不存在时返回 `TARGET_NOT_FOUND`，且不清除已有的成功记录。
- [x] 不自动删除管理记录。
- [x] 不承诺恢复此前用户手工设置的另一个自定义图标。确认文案和成功提示都说明了这一点。

依赖：M1-06。

验证记录（2026-11-11）：

- 命令 `restore_managed_icon` 只接收已保存应用 ID。调用 `NSWorkspace.setIcon` 时图标参数为空。
- 成功后清除 `lastAppliedIconId` 和 `lastAppliedAt`。图标列表和管理记录保留。
- 系统接口返回失败时沿用 `NATIVE_API_FAILED`，不推测具体权限原因，也不改记录。
- 界面先弹出确认。取消确认不会调用接口。执行时按钮显示「正在恢复…」。
- `cargo test catalog::` 通过。先替换再恢复：PNG 字节仍在，管理记录仍在，成功记录被清空。目标删除后恢复失败，成功记录保持原样。
- `pnpm exec tsc --noEmit` 通过。
- 人工步骤：对一个已经用本工具换过图标的普通应用点「恢复」，确认后看 Finder 是否回到应用自带图标。已保存的 PNG 应还在列表里。Dock 中已打开的图标可能要退出应用再打开才更新。

恢复显示问题修复（2026-11-12，待人工验收）：

- 恢复成功后清除上次应用记录，但原列表行首会回退到仍被选中的自定义素材，造成恢复后仍显示旧图标。现在没有上次应用记录时，行首通过已登记应用 ID 读取系统图标；读取失败显示占位。保留所选素材及图标库，恢复后重新读取图标。
- `cargo test catalog::` 通过（5 项）：临时 App 恢复后选中素材和 PNG 保留，系统图标可编码为 PNG，未知 ID 被拒绝。`pnpm exec tsc --noEmit` 和 `pnpm build` 通过。
- 待用户在真实 Tauri 窗口中对已替换的普通 App 点击恢复，分别检查列表行首、Finder 和 Dock；系统或 Dock 缓存可能延迟更新。此次不将模拟或原生 API 返回成功视为真实显示验收。

## M1-08：批量应用

**状态：** [x] 已完成

任务：

- [x] 实现批量操作入口。
- [x] 串行处理多个应用。
- [x] 读取每个应用的 selectedIconId。
- [x] 对每个 App 分别验证。
- [x] 汇总执行结果。
- [x] 实现进度显示。
- [x] 失败后继续其他应用。
- [x] 防止重复批量执行。
- [x] 批量完成后显示结果摘要。

验收：

- [x] 成功、失败、跳过数量准确。
- [x] 某一个 App 失败不影响其他项。
- [x] 不自动刷新 Dock。
- [x] 批量结果可以查看对应失败原因。

依赖：M1-07。

验证记录（2026-11-11）：

- 「全部应用」先确认，再按已保存记录逐个调用单个应用逻辑。没有选中图标的记为跳过。
- 命令不接收目标路径。进度通过 `batch-apply-progress` 显示为「正在处理 当前/总数」。
- 同一时间只能有一个批量任务。执行期间单个应用的应用、恢复和添加也会禁用。
- 完成后显示成功、失败、跳过数量，并列出失败和跳过的原因。不调用 Dock 刷新。
- `cargo test catalog::tests::batch_apply_continues_after_failure_and_skips_unselected` 通过：3 个应用分别为失败、成功、跳过；失败项没有写入成功记录，成功项写入了 `lastAppliedIconId`。
- `pnpm exec tsc --noEmit` 通过。

## M1-09：手动刷新 Dock

**状态：** [x] 已完成。用户确认刷新后程序坞图标没有变化。

任务：

- [x] 创建独立「刷新 Dock」按钮。
- [x] 显示确认提示。
- [x] 使用 Rust 端固定实现重启 Dock。
- [x] 不接收任意命令或参数。
- [x] 实现执行结果反馈。
- [x] 提示可能需要重启目标 App。

可评估通过 Rust Process 调用固定路径的 `/usr/bin/killall`，参数严格固定为 `Dock`，不得通过 Shell 拼接执行。

验收：

- [x] 用户取消时不执行。确认框取消后不会调用 `restart_dock`。
- [x] 确认后 Dock 可以正常重新启动。用户已点击刷新；程序坞进程重启后，已经固定的图标没有更新。
- [x] 不修改 Dock 的配置文件。实现只调用固定的 `/usr/bin/killall Dock`。
- [x] 不删除或重置用户固定的应用。没有读写 Dock 偏好设置。
- [x] 不自动触发 Dock 刷新。只有按钮确认后才会调用。

依赖：M1-08。

验证记录（2026-11-11）：

- 命令 `restart_dock` 没有参数。内部只使用 `/usr/bin/killall` 和参数 `Dock`，通过 `Command::new` 执行，不经过 Shell。
- `cargo test dock::` 通过。测试用替身确认收到的就是这两个固定值；失败时不报告成功，并说明没有修改 Dock 配置。
- `pnpm exec tsc --noEmit` 通过。
- 批量应用和单个应用都不会调用这个命令。
- 用户于 2026-11-11 反馈：刷新 Dock 后，程序坞里的图标没有更新。正确的人工办法是把目标应用从程序坞移除后再重新添加。自动移除并重新添加会改写程序坞固定项，因此不实现。提示文案已改为说明这一手动步骤。

后续调整（2026-11-12，待人工验收）：用户允许在手动确认后修改相关 Dock 固定项，以改善刷新；禁止重置 Dock 或改动无关项的约束保留。现按已登记应用的规范路径唯一匹配固定项，在原位置重建匹配项并重启 Dock；未匹配和重复匹配不会写入。写入前在应用数据目录的 `dock-backups` 保存原固定项列表，并在写入前再次核对是否发生变化。更新期间仍应避免用户修改 Dock，系统接口不能保证读取与写入之间完全原子。

- `cargo test dock::` 通过：模拟数据验证目标原位替换、其他项不变、无匹配不写入、重复匹配和异常格式拒绝。`pnpm build` 通过。
- `cargo test` 通过（29 项）；`pnpm build:local` 成功生成 ad hoc 签名的测试包，`codesign --verify` 通过且 Info.plist 包含用途说明。该包未公证。
- `cargo clippy` 完成，报告原有 `model.rs` 三处可折叠条件和 `storage.rs` 一处多余借用警告；`cargo clippy -- -D warnings` 因这四处原有警告失败，本次未改动无关代码。
- 自动化检查未操作真实 Dock。需要用户在测试包中确认刷新，检查目标图标、位置和其他固定项，并验证不同系统版本及运行中应用的行为；写入后系统缓存仍可能导致图标不变。
- 用户反馈图标未更新且其他固定项顺序正常；后续截图显示旧版“不会自动改动程序坞里的固定项”的提示，因此这次反馈不能作为新版固定项更新的验收结果。新版测试包二进制包含新版提示而不包含旧版提示，仍需完全退出旧版后重新打开测试包并验收。不能将固定项重建或 Dock 重启视为图标已更新。
- 用户随后退出旧版并运行新版，确认显示“已在原位置更新”，表明匹配并执行了固定项写入及 Dock 重启；目标图标是否变化及其他固定项是否正常仍待确认。
- 用户进一步确认新版刷新后图标仍未变化、顺序正常，未通过验收。只读检查备份与当前 Dock 固定项显示 cmux 的位置及固定项总数不变，cmux 项的 GUID 已变化；固定项重建确实发生，但未证明图标刷新。目标应用是否运行及 Finder 图标情况待用户确认。
- 用户确认 cmux 当时未运行、应用后图标曾更换；刷新后搜索结果中出现蓝色文件夹 `cmux.app`，同时截图还有一个独立的 `cmux` 应用结果。只读检查 `/Applications/cmux.app/Contents/Info.plist` 存在，Dock 中该项更新前后路径和类型相同；目前不能确定截图中的文件夹与真实应用的关系或成因。待用户确认 Finder 应用程序目录中的图标及能否打开。没有改动或恢复用户应用。
- 用户随后确认 Finder「应用程序」里的 cmux 也显示成文件夹，但仍能打开。读取系统图标与验证签名时受当前执行环境限制，结果不足以确定成因。建议用户从新构建中手动尝试恢复默认图标，保留图标素材；结果待确认。
- 由于真实图标刷新失败且出现待调查现象，代码暂时禁用 Dock 固定项重建：UI 两处入口禁用，后端命令在读取或写入 Dock 前返回不可用。已有正在运行的旧版本不受该代码更改影响，需要退出并启动新构建。`cargo test dock::` 通过（3 项）。
- `pnpm build:local` 成功，生成的测试包 `codesign --verify` 通过，二进制包含后端停用提示；该包未公证。

诊断准备（2026-11-17，待人工测试）：

- 按 `docs/测试可用方案.md` 开始 M1-09 诊断，仅执行只读环境检查；未更改应用、Dock 或缓存，Dock 刷新保护仍停用。
- `sw_vers` 显示 macOS 27.0（26A428）；`dockutil` 不在 PATH 中，`lsregister` 存在。`cmux.app` 及其 Info.plist 存在，但未确认 Finder 显示、签名或运行状态。
- 沙箱内 `getconf DARWIN_USER_CACHE_DIR` 失败，经批准在沙箱外只读查询成功；对应的 `com.apple.dock.iconcache` 存在。`pgrep` 因环境无法获取进程列表，未确认 cmux 是否运行。
- 真实实验需要先确认测试 App、初始图标与运行状态，以及重启 Dock 的影响；缓存删除和修改 Dock 固定项另需明确确认。不得把命令执行或模拟测试当作 Dock 显示已更新。
- 用户同意使用 Dock 中未运行的 `/Applications/cmux.app` 作为测试目标。只读 `defaults read com.apple.dock persistent-apps` 显示该应用存在固定项；沙箱内 `codesign --verify` 报告签名无效，但沙箱外只读复核通过，不能据沙箱内结果认定签名损坏。当前仍需用户确认测试前 Finder 与 Dock 图标是否不同，才能有效观察刷新；尚未执行 `touch`、重启 Dock 或修改应用。
- 用户确认 Finder 已显示新图标而 Dock 仍是旧图标。沙箱外尝试 `/usr/bin/touch /Applications/cmux.app && /usr/bin/killall Dock`，`touch` 返回 `Operation not permitted`，因此 `killall` 未执行，Dock 未重启；未清理缓存或修改 Dock 固定项。系统未提供明确原因，不能断定为哪项权限限制。方案 A 的步骤 1 未完成，效果未知。
- 根据用户要求，新增由 Icon Manager 本身执行的单应用「Dock 诊断」：用户选择已登记应用并确认后，验证路径与 Bundle Identifier，尝试更新应用包根目录修改时间，成功后固定调用 `/usr/bin/killall Dock`；不会修改 Dock 固定项或删除缓存。操作结果不等同于图标刷新成功，既有固定项刷新仍停用。针对临时应用的 `cargo test --offline dock::`（4 项）和 `pnpm build` 通过，未操作真实 Dock。新的测试包使用 ad hoc 签名，重建后可能需要重新授权；需用户运行测试包并人工确认真实结果。
- `pnpm build:local` 成功，`codesign --verify` 通过；测试包包含更新后的应用管理用途说明，但未公证。
- 用户运行测试包中的 cmux「Dock 诊断」：界面报告已更新应用包根目录时间并重启 Dock，但用户确认 Dock 图标未更新。沙箱外只读 `codesign --verify --verbose=2 /Applications/cmux.app` 通过，目录修改时间为 2026-11-17 16:52:29。测试仅覆盖本机 cmux，不能推断其他 App 或系统版本；步骤 2（LaunchServices）尚未执行。
- 根据用户确认，新增独立「Dock 诊断：登记」入口：再次校验已登记应用路径和 Bundle Identifier，确认后调用固定路径的 `lsregister -f` 重新登记所选应用，登记成功才重启 Dock；无 Shell，不删除缓存或修改 Dock 固定项。失败时区分登记与重启，界面明确说明操作成功不代表图标已更新；真实系统登记及显示效果仍待用户运行测试包确认。
- 本次 `cargo test --offline dock::`（4 项）、`pnpm build`、`pnpm build:local` 和测试包 `codesign --verify` 均通过；单元测试通过替身验证登记与重启顺序及失败分支，没有修改真实 LaunchServices 或 Dock。测试包为 ad hoc 签名、未公证，可能需要重新授权。
- 用户运行 cmux 的「Dock 诊断：登记」，界面报告重新登记并重启 Dock，用户确认 Dock 图标仍未更新。该结果只覆盖本机 cmux；未执行缓存清理或固定项移除再添加。
- 2026-11-17 经用户明确同意，以命令行备份当前用户 `com.apple.dock.iconcache` 到仓库根目录 `.dock-iconcache-backup.XXXXXXXX.local`，逐字节核对并复核文件标识后删除原缓存，再重启 Dock。系统已生成新的同名缓存；备份受 `.gitignore` 忽略，不会自动恢复。未修改 Dock 固定项或目标应用；是否更新 cmux 的 Dock 图标仍待用户观察。该实验不是 Icon Manager 的内置功能。
- 用户确认缓存清理和 Dock 重启后 cmux 的 Dock 图标仍未更新。目录时间、LaunchServices 登记及用户 Dock 缓存三项实验均未达到刷新效果，不能据此断定所有应用或系统版本均无可行方案。
- 经用户同意，新增单应用「Dock 诊断：重新固定」：确认后唯一匹配目标、备份并校验原固定项，暂时移除目标、重启 Dock 并等待约三秒，确认固定项未变化后保留目标原字段、变更 GUID 并在原位置重新添加，再重启 Dock。发生失败时，仅在当前状态与已知状态一致时尝试恢复；发生并发变化时不覆盖，报告备份位置。突然中断无法保证自动恢复，读取与写入间也无法完全原子；三秒等待不证明 Dock 已完成读取。真实 Dock 实验与图标结果待用户确认，原有批量固定项刷新保持停用。
- `cargo test --offline dock::`（5 项）、`pnpm build`、`pnpm build:local` 和测试包 `codesign --verify` 均通过；固定项顺序、回退及并发变化测试均使用模拟数据，没有操作真实 Dock。测试包为 ad hoc 签名，未公证，可能需要重新授权。
- 用户真实运行两阶段重新固定诊断后反馈 cmux 被移除但未自动添加，实验未通过。只读检查发现当前 19 项与原 20 项移除 cmux 后的备份逐字段一致；已在再次核对条件成立后从备份恢复原固定项并重启 Dock。重启后只读检查显示 20 项、cmux 在第 12 位，且与备份逐字段一致；实际界面显示待用户确认。原因尚不明确，不能推断具体失败阶段；代码已停用重新固定诊断，旧版运行进程不受影响，需完全退出。备份为 `~/Library/Application Support/com.iconmanager.app/dock-backups/6cbb1fdb-56de-40ec-b8dc-9cc776d809af.plist`。
- 停用保护更新后，`cargo test --offline dock::`（5 项）、`pnpm build`、`pnpm build:local` 及测试包 `codesign --verify` 均通过；新测试包已打包，仍需退出旧版，用户界面恢复情况待确认。
- 用户确认 cmux 已重新出现在 Dock，视觉计数为第 13 位；固定应用列表的原始索引为第 12 项，二者计数范围可能不同。旧版界面截图显示诊断报告已执行两阶段重新固定并重启；代码在第二次重启前读回了写入的固定项，但重启后未再次检查，不能证明 Dock 最终保留或显示该项。用户此前观察及后续只读检查都显示 cmux 当时缺失；具体原因仍未知。旧版需完全退出，新的固定项诊断保持停用。
- 用户进一步确认，恢复后的 cmux Dock 固定项仍显示旧图标。两阶段实验未达到刷新目标，不应把恢复固定项或重启 Dock 判定为图标更新成功。
- 用户确认其他 Dock 固定项正常。只读检查本机 cmux 0.65.2 的 Info.plist 发现 `NSDockTilePlugIn` 为 `CmuxDockTilePlugin.plugin`；插件二进制包含 `setDockTile:`、`setContentView:` 和 `setIcon:forFile:options:` 等符号字符串，但仅凭字符串不能断定运行路径或它是本次问题的原因。Apple 文档说明 Dock 插件可在应用未运行时自定义 Dock 图块（https://developer.apple.com/documentation/appkit/nsdocktileplugin?changes=__3）；cmux 用户报告过自定义 Dock 图标困难（https://github.com/manaflow-ai/cmux/issues/7409），这是其他版本的用户报告，不是本机根因证明。后续优先只读研究插件与受控的无插件测试 App，不修改 cmux 内部文件或系统保护。
- 2026-11-17 用户反馈：应用图标后 Finder 已更新，Dock 未更新；「Dock 诊断：登记」后 Dock 仍未更新。本地配置里最近一次成功应用是 DeepSeek Harness（17:23，`/Applications/DeepSeek Harness.app`，`com.deepseek.dsh`）。只读检查确认该应用没有 `NSDockTilePlugIn`，当前 Dock 固定项 20 个，DeepSeek Harness 唯一匹配且位于原始索引 17。未修改 Dock。
- 按用户要求，把「Dock 诊断：重新固定」只对这一条已确认记录开放。其他应用的按钮保持不可用，批量固定项刷新仍停用。确认后仍会备份并校验原固定项，暂时移除、重启 Dock、在原位置变更 GUID 后重新添加、再次重启并核对；失败时只在当前状态可识别时尝试恢复。cmux 上一次实验曾出现移除后未自动加回，本次不能当作已经成功。
- `cargo test --offline dock::` 通过（5 项）。`pnpm build:local` 成功，测试包 `codesign --verify` 通过。新包二进制包含 DeepSeek 限定提示，编译器去掉了不可达的全局停用分支。测试包为 ad hoc 签名、未公证，可能需要重新授权。当时已有旧进程在运行，磁盘上的包已替换，但旧进程不受影响，必须完全退出后重新打开 `src-tauri/target/release/bundle/macos/Icon Manager.app`。真实图标和固定项结果待用户确认。
- 用户运行 DeepSeek Harness 的重新固定诊断后，界面报错「第二次重启后固定项状态不符合预期；无法安全确认原固定项是否恢复」，备份为 `~/Library/Application Support/com.iconmanager.app/dock-backups/f0988b68-34e4-4c6a-b198-c982c9531156.plist`。用户确认该项已从 Dock 消失。实验未通过。
- 只读核对时，备份有 20 项，DeepSeek Harness 在原始索引 17，GUID 为 2010634228。磁盘上的固定项和系统偏好实时值都是 19 项，并且与备份去掉这一项后逐字段一致，其他固定项没有变化。已先把当时的 19 项另存为同目录 `f0988b68-34e4-4c6a-b198-c982c9531156-before-restore.plist`，再写回原 20 项。写入后的读回与备份一致，随后重启 Dock。约 3 秒后再次读取仍是 20 项，与备份逐字段一致，DeepSeek Harness 位于索引 17，两侧仍是 ChatGPT 和 Herdr。屏幕上是否已经出现，待用户确认。程序当时拒绝自动恢复，是因为读到的状态不属于它允许覆盖的已知状态；不能据此断定诊断内部从哪一步开始偏离。
- 重新固定诊断已再次停用。后端在读取或修改 Dock 前直接返回停用，界面按钮不可点击。批量固定项刷新保持停用。`cargo test --offline dock::` 通过（5 项）。`pnpm build` 与 `pnpm build:local` 成功，新测试包 `codesign --verify` 通过，二进制包含停用提示。测试包为 ad hoc 签名、未公证。正在运行的旧进程仍可能包含可执行版本，必须完全退出，不能再次点击。
- 2026-11-17 用户要求调整需求：去掉 Dock 诊断和刷新 Dock；新增应用时把对应内置图标加入该应用；支持 ICNS。上述历史记录保留。产品代码已按新需求删除 Dock 命令和界面入口，并实现内置图标自动加入。详见下方「需求调整」。

## 需求调整：内置图标与移除 Dock 功能

**状态：** [ ] 代码已实现，待用户在新测试包中确认

用户于 2026-11-17 确认：

- 删除「刷新 Dock」和全部「Dock 诊断」。应用不再读取、重启或修改 Dock。
- 新增应用时，按已核实的 Bundle Identifier 自动加入对应目录中的 PNG 和 ICNS。不自动应用到系统。
- 已有管理记录不自动补图标。
- 用户导入同样支持 PNG 和 ICNS。

已核实的标识见 `docs/BUILTIN_ICONS_REQUIREMENTS.md`。本机 ChatGPT.app 的标识是 `com.openai.codex`。

验证：

- `cargo test --offline --lib` 通过（29 项）。其中新增测试确认 kitty 的临时素材目录会复制 1 个 PNG 和 1 个真实 ICNS，不写入 `lastApplied`；无匹配且没有用户图标时拒绝保存。
- `pnpm exec tsc --noEmit` 通过。`pnpm build:local` 成功，测试包 `codesign --verify` 通过。包内包含 `resources/builtin-icons`，界面包不再包含「刷新 Dock」或「Dock 诊断」。测试包为 ad hoc 签名、未公证。
- 未在真实界面点击新增应用，也未把 ICNS 应用到真实 App。需要用户完全退出旧进程后打开新测试包确认。

## M1-10：异常处理与安全加固

**状态：** [x] 已完成

任务：

- [x] 审查所有 Tauri Commands。
- [x] 审查 Tauri Capabilities。
- [x] 验证所有文件路径。
- [x] 检查符号链接与路径穿越风险。
- [x] 防止修改工具自身或非预期应用。
- [x] 限制所有写文件操作范围。
- [x] 处理图片文件损坏。
- [x] 处理 JSON 配置损坏。
- [x] 处理应用移动、卸载及权限不足。
- [x] 检查是否存在不必要的网络调用。
- [x] 检查是否存在后台驻留行为。
- [x] 编写关键安全测试。

验收：

- [x] 没有任意文件写入接口。
- [x] 没有任意命令执行接口。
- [x] 无 `sudo` 和提权。
- [x] 无后台监测、LaunchAgent。
- [x] 不能通过恶意文件名删除任意文件。
- [x] Tauri 权限遵循最小权限。
- [x] 全部安全测试通过。

依赖：M1-09。

验证记录（2026-11-11）：

- 图标替换、恢复和批量应用只接收已保存应用 ID。预览也只按图标 ID 读取托管文件。
- 唯一的进程调用是无参数的 `restart_dock`，程序和参数都写死。没有 Shell，没有 `sudo`。
- Capabilities 只有 `core:default` 和 `dialog:allow-open`。没有文件系统或命令插件授权。
- 前端业务代码没有网络请求。没有 LaunchAgent 或后台监听。
- 损坏图片会被拒绝。损坏 JSON 不会被空配置覆盖。应用路径失效时替换和恢复都失败，且不把失败记成成功。
- 开发模式会替换自身所在 `.app` 的检查仍保留；当前开发进程不在 `.app` 包内，因此这项只在打包运行时生效。
- `cargo test` 通过，29 项。其中安全测试覆盖恶意文件名、外部符号链接、损坏配置和未知应用 ID。
- `pnpm exec tsc --noEmit` 通过。

说明：安全原则从 POC 开始执行，本任务是集中复查，并不是等到最后才实现安全措施。

## M1-11：UI 完善和交互优化

**状态：** [ ] 实现完成，待用户人工验收

任务：

- [x] 优化深色主题。
- [x] 统一按钮、间距和字体层级。
- [x] 优化手风琴展开效果。
- [x] 优化图标缩略图和选中样式。
- [x] 处理窗口缩放。
- [x] 完善空状态、加载、失败反馈。
- [x] 增加必要的悬浮提示。
- [x] 支持拖拽 `.app` 和 PNG。
- [x] 完成键盘可访问性检查。

视觉样式优先考虑简洁、现代、低干扰的 macOS 工具风格。

不新增第三个业务页面。

验收：

- [ ] 与用户草图保持主要布局一致。待用户确认视觉方向。
- [x] 操作反馈明确。空状态、加载骨架、进度条、批量结果、成功/错误提示和自定义确认框已接入。
- [ ] 拖拽与文件选择均可使用。文件选择保持可用；原生拖拽已接入并通过模拟事件检查，尚待真实 Finder 拖拽验证。
- [ ] 主要窗口尺寸下布局正常。920×720 与 600×480 浏览器渲染检查无横向滚动，待真实 Tauri 窗口确认。

依赖：M1-10。

验证记录（2026-11-12）：

- 视觉与布局：用无头 Chrome 注入模拟应用数据，检查了列表页、展开态、拖拽覆盖层、新增页、编辑页和确认框。920×720 与 600×480 下均无横向溢出（`scrollWidth` 等于视口宽度）。
- 窗口：`tauri.conf.json` 默认窗口改为 920×720，最小 600×480，显式开启 `dragDropEnabled`，并固定深色窗口主题。
- 拖拽：`.app` 拖到列表页会进入新增页并预填应用；PNG 拖到已展开应用或编辑页会加入图标库/草稿。Tauri `onDragDropEvent` 已接入，模拟 `drag-enter` 能显示覆盖层。真实 Finder 拖拽未验证。
- 键盘：自动化检查确认 Enter 展开、Escape 收起、收起内容带 `inert`、方向键在原生 radio 图标组中切换选中、Escape 关闭确认框。
- 其他交互：静态 `window.confirm` 改为可聚焦、可 Escape 关闭的 `<dialog>` 确认框；批量应用增加进度条和结果摘要；图标预览加载增加骨架屏和失败占位。
- 检查命令：`pnpm exec tsc --noEmit` 通过；`pnpm build` 通过（34 modules，重新生成 `dist`）；`pnpm tauri dev` 编译并启动成功。未修改 Rust 业务代码，未重新运行 `cargo test`。
- 待人工验收：与草图/视觉偏好是否一致；真实 Finder 拖拽 `.app` 和 PNG；真实窗口缩放；确认框的键盘与鼠标手感。


## M1-12：打包与完整回归

**状态：** [ ] 未开始

任务：

- [ ] 运行前端类型检查。
- [ ] 运行前端生产构建。
- [ ] 运行 Rust 单元测试。
- [ ] 运行 Rust Clippy 检查。
- [ ] 构建 macOS 应用包。
- [ ] 在真实系统中运行打包版本。
- [ ] 验证正式包的权限行为。
- [ ] 验证添加、编辑、删除。
- [ ] 验证多图标切换。
- [ ] 验证单个替换。
- [ ] 验证批量替换。
- [ ] 验证恢复默认。
- [ ] 确认不提供 Dock 刷新，也不修改系统程序坞固定项。
- [ ] 验证退出并重启工具的数据持久性。
- [ ] 检查开发期调试输出是否包含不必要的敏感路径。
- [ ] 总结打包、签名和分发限制。

推荐检查命令，按实际项目脚本调整：

- `pnpm exec tsc --noEmit`
- `pnpm build`
- `cargo test`
- `cargo clippy`
- `pnpm tauri build`

所有测试命令必须真实执行。不能因为 AI 判断代码看起来正确，就标记测试通过。

验收：

- [ ] 正式构建成功。
- [ ] 核心功能人工回归通过。
- [ ] 无阻断性安全问题。
- [ ] 已知限制有明确说明。
- [ ] 用户确认 MVP 满足要求。

依赖：M1-11。

## Gate 2 — MVP 完成确认

**状态：** [ ] 未通过

必须满足：

- [ ] M1-01 至 M1-12 全部完成。
- [ ] PRD 核心需求全部实现。
- [ ] 单个和批量图标替换成功。
- [ ] 恢复默认正常；不提供 Dock 刷新，也不修改系统程序坞固定项。
- [ ] 本地数据可靠。
- [ ] 权限失败处理安全。
- [ ] 正式打包通过验收。
- [ ] 用户明确确认 MVP 完成。

---

# 4. 测试策略

## 4.1 前端

测试重点：

- 页面与导航。
- 手风琴交互。
- 图标选中。
- 表单验证。
- 操作按钮状态。
- 批量结果显示。
- 错误和空状态。

## 4.2 Rust

测试重点：

- 路径校验。
- 图片格式校验。
- 数据序列化和反序列化。
- JSON 原子写入。
- 非法路径与符号链接。
- 配置损坏。
- 图标映射关联。
- 批量执行结果统计。

测试文件读写应使用临时目录，不得随意修改真实 `/Applications` 下的应用。

## 4.3 人工系统测试

下列测试必须在真实 macOS 环境进行：

- 原生图标替换。
- Finder 图标显示。
- Dock 图标显示。
- App 管理权限行为。
- 权限受限 App 的失败处理。
- 恢复默认图标。
- 确认应用不刷新 Dock，也不读取或修改 Dock 固定项。
- 打包版权限验证。

如果当前 AI 环境无法执行，必须明确标记「待人工测试」，并提供具体操作步骤。

---

# 5. 任务执行状态

当前阶段：`Phase 5 — 第 1～5 轮全部实现、全量核查与 v1.0.0 打包已完成，待用户在真实 macOS 完成 P5-05 实机与发版验收。`

当前任务：`P5-05 已完成公钥接入、全量检查与 v1.0.0 安装包构建核查，等待用户配置 GitHub Secret TAURI_SIGNING_PRIVATE_KEY 并实机验收。`

下一步任务：`用户安装验收 Icon Manager_1.0.0_aarch64.dmg、配置 GitHub Secret 并推送 Tag 触发 Release；确认通过后更新 P5-05 为最终验收完成。`

阶段一门禁：`通过。权限受限失败场景按用户决定延后。`

阶段二门禁：`未通过`

最后完成任务：`P5-04（P5-01、P5-02、P5-04 已完成；P5-03 与 P5-05 已完成实现、检查与打包，待用户实机最终验收）`

待验收事项：`Phase 2 的内置图标自动加入及 ICNS 应用效果待确认（Gate 2 独立保留）。Phase 3（v1.4）已于 2026-11-27 验收通过。Phase 4（P4-01～P4-07）已于 2026-11-30 验收通过。Phase 5 的 v1.0.0 .dmg 安装、旧数据迁移、Gatekeeper 行为与 GitHub Releases 端到端检查更新/热升级待用户在实机最终验收。`

最近测试结果：`2026-12-01 P5-05 全量检查与 v1.0.0 打包核查通过：已填入 Ed25519 公钥（92F6B9737CC57F76）并加固 .gitignore；tsc --noEmit、vite build（53 modules）、4 组前端单测、cargo test --offline --lib（65 passed, 0 failed）、cargo clippy --offline --lib（0 新增警告）均通过；Icon Manager_1.0.0_aarch64.dmg（9.56 MiB）与 Icon Manager.app（11.21 MiB）ad hoc 签名校验、plutil、ICNS 与 74 PNG 一致性均通过；仓库源码无禁止字符串，二进制除 tauri-plugin-updater 官方自带自替换调用外无 Dock/提权禁止词。详见 docs/TASKS-PHASE5.md。`

### 专项原型 KO-01

- [ ] **悬浮球按键环绕应用内原型，待实机验收。** 用户已指定按 [按键环绕需求](PRD-KEYSTROKE-ORBIT.md)启动实现。「效率工具」提供手动启停的专用按键预览。独立透明浮层按球心定位，并在贴边时缩小轨道和减少可见槽位。按键从球前偏右入场，满载上限 16 个，覆盖约四分之三圈。预览会话关闭时立即清空浮层。
- 自动检查已通过 `pnpm build`、5 组前端测试和 `cargo test --offline --locked --lib`（67 项）。`cargo clippy --offline --locked --lib` 完成，报告 `catalog.rs`、`model.rs`、`storage.rs` 的 6 条现有警告。本地调试 `.app` 已打包并通过 `codesign --verify --deep --strict` 和 `plutil -lint`。
- 动效试验加入逐键触发的局部暖金光弧和球体轮廓对后侧光雾的遮挡。新版 `pnpm build`、轨道单测、本地调试 `.app` 打包及签名与 `Info.plist` 核查通过。另用本机 WebKit 模拟输入验证光弧亮起、后侧遮罩、16 字形限额和会话清空。新版动效观感待实机验收。
- 根据用户观察重做景深和退场。字形、光雾与光弧共用轨道坐标，字形近大远小并带冷暖高光。停输约 1 秒后继续沿轨道滑行，最多再用 680 毫秒渐隐。期间恢复输入时，已退场中的字形接续原进度，单个字形寿命上限为 2 秒。`pnpm build`、5 组前端测试及 Rust 按键浮层的 2 项测试通过。WebKit 模拟输入验证了共同轨道、字形光泽、景深、停输滑行及恢复输入。调试 `.app` 已重新打包，视觉观感待实机验收。
- 新一版从球前沿轨道向右偏移约 18 pt，光弧和字形共用起点。普通按键用香槟金与冷银，`⌘`、`⇧`、`⌥`、`⌃` 用淡蓝紫与独立细光边，光弧颜色随按键类型变化。`pnpm build` 和 5 组前端测试通过。WebKit 模拟输入验证偏右起点、两类光弧色、四个连续修饰键和满载限制，并在浅色与深色背景下检查预览。调试 `.app` 已重新打包并核查签名和 `Info.plist`。
- 用户认可当前应用内预览动效，并确认将现有原型、测试与文档提交至 GitHub。此确认覆盖动效观感。
- 待人工验收包括 16 个字形的实际辨识度、贴边和多屏下的球心跟随、点击穿透及全屏中的窗口层级。跨应用输入监控待用户单独确认。第五阶段仍按 `P5-05` 的既有验收流程推进。
- 2026-12-02 完成 [OPTIMIZATION-KEY-ORBIT.md](OPTIMIZATION-KEY-ORBIT.md) 第 1 轮（`KO-W1`～`KO-W4`、`KO-P2` 部分）：补齐空闲 `3.5s` 防抖 `orderOut`、贴边自然裁切与 `visibleFrame` 回退、全屏属性同步、`PADDING = 24pt`、光雾透明度 `[0, 1]` 钳制与平滑续接、CI 测试补全；`tsc --noEmit`、`vite build`（58 modules）、5 组前端测试、`cargo test --offline --locked --lib`（70 passed）与 `cargo clippy --offline --locked --lib`（0 新增警告）通过，窗口边界与全屏效果待实机验收。
- 2026-12-02 按用户指令移除临时输入预览并接入 macOS `CGEventTap(ListenOnly)` 只读全局按键监听（`KO-I1`～`KO-I4`、`KO-P2`）：保留紧凑轨道 `76 × 46 pt` 与按宽可变弧距（普通 `24px` / 特殊 `32px`），在「通用设置」与右键菜单新增「显示按键」开关，支持密码框 `IsSecureEventInputEnabled` 静默、展开圆环按键自动收起及一键打开输入监控设置；`tsc --noEmit`、`vite build`（57 modules）、5 组前端测试、`cargo test --offline --locked --lib`（72 passed）、`cargo clippy --offline --locked --lib`（0 新增警告）及 `pnpm build:local`（`11.26 MiB`，ad-hoc 签名与 `Info.plist` 核查通过）均完成，待实机验收。
- 2026-12-02 完成 [OPTIMIZATION-KEY-ORBIT.md](OPTIMIZATION-KEY-ORBIT.md) 第 2 轮视觉与性能升级（`KO-V1`～`KO-V3`、`KO-P1`）：修饰键改为完整 `36 × 36px` 细光环 + 入场扫光，新增字符入场字面扫光与沿轨渐变短尾流光，后弧三层加 3D 球体遮罩并与专注钟外环联动避让（`42px`），强化浅色背景暗墨对比投影并用 `React.memo` / 去常驻 `blur` 优化渲染；`tsc --noEmit`、`vite build`（57 modules）、5 组前端测试、`cargo test --offline --locked --lib`（72 passed）、`cargo clippy --offline --locked --lib`（0 新增警告）及 `pnpm build:local`（`11.26 MiB`，`codesign --verify` 与 `plutil -lint` 通过）均完成，待实机验收。
- 2026-12-02 按用户选定「选项 A」优化 `src-tauri/src/key_orbit_input.rs` 的 `Shift` 显示策略（`ModifierTapState`）：`Shift + 字母/数字/标点/空格` 仅显示大写/上档字符而不显示 `⇧`；`Shift` 与 `⌘/⌥/⌃` 快捷键或导航/编辑键（`⇥/←/→/↑/↓/⏎/⌫/⌦/⎋`）保留 `⇧`；单独轻点并松开 `Shift` 在松开时显示一次 `⇧`，并在安全输入/重挂/无映射键时清零待发状态；`cargo test --offline --locked --lib`（77 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）与 `CARGO_NET_OFFLINE=true pnpm build:local`（`11.26 MiB`，`codesign --verify --deep --strict` 与 `plutil -lint` 通过）均完成，待实机验收。
- 2026-12-02 新增 5 套按键配色预设（`gold` 流金星银 / `jade` 青玉琉璃 / `frost` 霜雪星冰 / `crimson` 绯霞鎏金 / `aurora` 星渊极光，持久化至 `config.json` 并全套联动字面/光环/光雾/光弧/流光），并升级「输入监控」权限自动刷新、右键报错内联显示、「重新检测 / 重启应用」按钮与假开启排查引导及 Release 说明；`tsc --noEmit`、`vite build`（58 modules）、5 组前端单测、`cargo test --offline --locked --lib`（78 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）与 `CARGO_NET_OFFLINE=true pnpm build:local`（`11.28 MiB`，`codesign --verify --deep --strict` 与 `plutil -lint` 通过）均完成，待实机验收。
- 2026-12-04 新建 [OPTIMIZATION-V1.2.md](OPTIMIZATION-V1.2.md)：v1.1.0 代码审查后的下一版优化方案（B-1～B-5 修复、I-1～I-5 图标展示、K-1～K-7 按键显示含合并显示、N-1 更多图片格式、N-2 应用更新提醒），用户已确认范围；本次仅更新文档，未改代码，待按第 1 轮开始实施。
- 2026-12-04 完成 [OPTIMIZATION-V1.2.md](OPTIMIZATION-V1.2.md) 第 1～8 轮全部开发与本地构建打包（`B-1`～`B-5`、`I-1`～`I-5`、`K-1`～`K-7`、`N-1`～`N-2`）：实现列表待应用态与图标「上次应用」双角标、`F1`～`F12`/导航键映射与横条模式说明、`icons/previews/` 忠实预览与 512px 双底色多尺寸弹层/规范副本、悬停 4 项操作与搜索筛选、JPG/WebP/HEIC/TIFF 转 PNG 导入、打开设置页应用版本更新检测与分组批量确认名单，以及按键显示范围过滤、应用排除、字号/时长分级、安全输入首次锁提示、输入源语言提示与可选「合并组合键 / 合并连按」开关（默认关闭）；`tsc --noEmit`、`pnpm build`（59 modules）、5 组前端测试（`dock-layout`、`key-orbit-layout`、`focusTimer`、`devTools`、`updaterState`）、`cargo test --offline --locked --lib`（91 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）与 `CARGO_NET_OFFLINE=true pnpm build:local`（`11.34 MiB`，`codesign --verify --deep --strict` 与 `plutil -lint` 通过）全部通过，待用户在真实 macOS 实机验收（Gate 2 与第五阶段验收状态保持独立不变）。
- 2026-12-04 用户确认 [OPTIMIZATION-V1.2.md](OPTIMIZATION-V1.2.md) 第 6 节全部 16 项实机验收通过并更新版本号至 `1.2.0`：`tsc --noEmit`、`pnpm build`（59 modules）、5 组前端测试、`cargo test --offline --locked --lib`（91 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）及 `CARGO_NET_OFFLINE=true pnpm build:local`（`11.34 MiB` / `11764 KB`，`codesign --verify --deep --strict` 与 `plutil -p` 确认 `1.2.0`）全部通过。
- 2026-12-11 按用户确认完成两项交互优化，待实机验收：
  1. **圆环旋转缩放开合动效重构**：去掉 `ring-slot-bloom` 48% 分段折线、外层叠加缩放及 `.dock-ring-disk` 实时 `backdrop-filter`，改由 `.dock-ring-orbit-layer` 以 `prepare -> rAF -> in` 与 `onAnimationEnd` 驱动单段旋转缩放（并同步槽位反向旋转使图标保持端正），中心阴阳球保持原位不闪烁；
  2. **访达（Finder）管理与右键「新建访达窗口」**：新增「添加访达 / 选择访达」快捷入口与 `clear_managed_icon_selection`（「使用默认」），`/System/` 及访达在前端标为「仅程序坞」并限制系统替换/恢复/批量跳过，程序坞与圆环右键访达提供「新建访达窗口」（`Info.plist` 新增 `NSAppleEventsUsageDescription`，由 `spawn_blocking` 调用 `NSAppleScript` 并在 `-1743` 未授权时提示前往「系统设置 → 隐私与安全性 → 自动化」授权）。
  - 检查结果：`tsc --noEmit`、`pnpm build`（59 modules）、5 组前端测试（`dock-layout`、`key-orbit-layout`、`focusTimer`、`devTools`、`updaterState`）、`plutil -lint src-tauri/Info.plist`、`cargo test --offline --locked --lib`（93 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）及 `pnpm build:local`（`Icon Manager.app` `11.37 MiB`，`codesign --verify --deep --strict` 与 `plutil -lint` 通过）全部通过；真实 macOS 动画手感与首次触发访达自动化授权待用户实机验收（Gate 2 与第五阶段验收状态保持独立不变）。
- 2026-12-11 完成访达（Finder）7 张内置图标规整入库：将用户提供的 7 张 JPG 经外部泛洪抠除白底与边缘去白边后统一规整为 512×512 透明背景 PNG（主体占比 `0.832`）放入 `src-tauri/resources/builtin-icons/finder/`，并在 `src-tauri/src/builtin.rs` 注册 `com.apple.finder`（7 张）及更新 `docs/BUILTIN_ICONS_REQUIREMENTS.md`；`cargo test --offline --locked --lib`（93 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）及 `pnpm build:local`（`Icon Manager.app` `13.10 MiB`，`codesign --verify --deep --strict` 通过，包内含完整 7 张 `finder` PNG）全部通过。
- 2026-12-11 将访达（Finder）改为内置自动接入（`ensure_finder_entry`）：启动与加载列表时自动补入访达（默认紧随本应用其后且不干扰用户拖拽排序），初始不选中自定义图标（即默认使用系统原始访达图标）并预装 7 张内置访达图标，选中任意图标即在自有程序坞与圆环生效、点「使用默认」切回原图标；移除手动「添加访达 / 选择访达 / 删除记录」入口及后端 `describe_finder_app`，并在编辑与删除接口锁定访达不可删除/改绑且允许清空图标回到默认显示。`tsc --noEmit`、`pnpm build`（59 modules）、5 组前端单测、`cargo test --offline --locked --lib`（94 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）及 `pnpm build:local`（`Icon Manager.app` `13.10 MiB`，`codesign --verify --deep --strict` 与 `plutil -lint` 通过）全部通过，待用户在真实 macOS 实机验收。
- 2026-12-11 按用户选定「方案 C（默认开启）」为按键星环新增轻量小星星动效（`src/key-orbit-stars.ts`、`src/KeyOrbit.tsx`、`src/key-orbit.css`）：唤醒星环时沿轨道环绕 10 颗闪烁漂浮的微星，每次敲击按键（安全输入锁除外）从入场处逸出 2 颗伴随轻重力飘散的小星芒（粒子池硬上限 18 颗），由前后两层 Canvas 2D 零模糊滤镜绘制并自动跟随 5 套按键主题色与前后弧球体遮罩，停打随光雾淡出归零，遵循 `prefers-reduced-motion`；`tsc --noEmit`、`pnpm build`（60 modules）、5 组前端单测（含新增星尘单测）及 `pnpm build:local`（`Icon Manager.app` `13.10 MiB`，`codesign --verify --deep --strict` 与 `plutil -lint` 通过）全部通过，视觉效果待实机验收。
- 2026-12-11 完成 `v1.3.0` 版本升级、全套校验与安装包构建（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json`、`src/hooks/useAppUpdater.ts`、`README.md`）：`tsc --noEmit`、`pnpm build`（60 modules）、5 组前端测试（`dock-layout`、`key-orbit-layout`、`focusTimer`、`devTools`、`updaterState`）、`plutil -lint src-tauri/Info.plist`、`cargo test --offline --locked --lib`（94 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）、`pnpm build:dmg`（产出 `src-tauri/target/release/bundle/dmg/Icon Manager_1.3.0_aarch64.dmg`，`11.40 MiB`）与 `pnpm build:local`（产出 `src-tauri/target/release/bundle/macos/Icon Manager.app`，`13.10 MiB`，`codesign --verify --deep --strict`、`plutil -p` 确认 `CFBundleShortVersionString = "1.3.0"` 与 `NSAppleEventsUsageDescription` 且包内含完整 7 张 `finder` PNG）全部通过；真实 macOS 实机验收（圆环动画手感、访达首次自动化授权、星尘视觉效果）仍待用户确认（Gate 2 与第五阶段验收状态保持独立不变）。

**任务状态维护规则：**

- 未开始：`[ ]`
- 完成并验证：`[x]`
- 执行中或待人工验收：保留 `[ ]`，并在对应任务下增加说明。

每次完成任务后，同步更新上面的状态字段及对应任务复选框。

当实际代码与文档记录不一致时，必须先核对代码、测试和 Git 记录，不能盲目相信任务状态。

---

# 6. 通用 AI 执行指令

第三阶段的一次开发对应 `docs/TASKS-PHASE3.md` 中的一轮。执行该轮的全部任务，更新两份任务文档后停止。第 6 轮测试包已经生成，正在等待人工验收。已实现轮次的实机验收并入 `P3-17`，不单独返工。用户确认前不要重复打包，也不要宣布第三阶段完成。

当用户输入「开始下一步开发」时，严格执行以下过程：

1. 阅读 `PRD.md` 和 `TASKS.md`。
2. 检查当前项目实际状态。
3. 找到当前阶段前置条件已经满足的首个未完成任务。
4. 简要说明即将执行的任务与范围。
5. 仅实现该任务所需的代码。
6. 执行可以执行的检查与测试。
7. 总结修改和结果。
8. 验证通过后更新 `TASKS.md`。
9. 输出下一个任务编号。
10. 停止本轮开发。

不得未经明确要求自动继续下一个任务。

遇到阶段门禁时，必须停止并请求人工验收。

遇到重大技术问题时，应停止当前任务并报告，不得用未经授权的新架构、新权限或系统修改方式绕过。

---

# 7. 首次开发指令

以下是首次交给 AI Coding Agent 的开发要求：

请先阅读项目根目录中的 `PRD.md` 和 `TASKS.md`。

当前项目处于 Phase 1 POC 阶段。

请严格按照 `TASKS.md` 执行当前第一个可执行任务 `P0-01：初始化 Tauri 项目`。

要求：

- 只完成 P0-01。
- 使用 Tauri 2 + React + TypeScript + pnpm。
- 不提前实现图标替换或 MVP 功能。
- 不引入无关依赖。
- 完成后运行必要检查。
- 更新 TASKS.md 中的任务状态。
- 总结改动、测试结果和下一步任务。
- 完成后停止，不自动继续。

---

# 8. 后续开发指令

用户之后只需输入：

**开始下一步开发**

AI 应当按照第 6 节的规则自动识别下一项任务。

如果用户要求直接开始第二阶段，但 Gate 1 未通过，AI 必须先提示人工验收，而不是直接开发。

如果用户提出 PRD 以外的新需求：

1. 说明是否属于当前阶段。
2. 分析影响。
3. 建议如何调整 PRD 和任务列表。
4. 未获得确认前不修改既定范围。

---

# 9. 开发完成的定义

项目完成不等于代码全部生成。

只有满足以下条件，才能认为开发完成：

- 功能满足 PRD。
- 原生行为经过真实验证。
- 测试结果可复现。
- 权限失败有安全处理。
- 没有隐式后台行为。
- 打包构建正常运行。
- 文档与代码状态一致。
- 用户完成最终验收。

**任何未经实际验证的实现都不能被描述为“已完全可用”。**
