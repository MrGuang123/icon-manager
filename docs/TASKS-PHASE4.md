# 第四阶段任务：全屏悬浮体验与程序员效率工作台

> 状态：2026-11-30 第四阶段全部 5 轮（P4-01～P4-07）已完成并经用户实机最终验收通过  
> 需求：`docs/PRD-PHASE4.md` v1.0  
> 规则：沿用 `AGENTS.md` 与 `docs/TASKS.md` 的单轮执行、真实验证和安全约束

用户明确要求启动第四阶段后，按下列轮次推进。每次开发只执行一轮，完成该轮的实现和适用检查后停止。窗口、全屏空间与系统交互未由用户在真实 macOS 确认前，不标记为最终验收通过。

| 轮次 | 任务 | 交付 | 状态 |
| --- | --- | --- | --- |
| 第 1 轮 | P4-01～P4-02 | Schema v1 扩展（`fullscreenOverlay` 与 `snippets`）、`NSPanel` 全屏叠加窗口与「全屏空间可见」开关 | 已完成并验收通过（2026-11-30） |
| 第 2 轮 | P4-03 | 移除悬浮球右下角齿轮，接入零裁切右键阴阳球统一菜单（含退出入口） | 已完成并验收通过（2026-11-30） |
| 第 3 轮 | P4-04 | 阴阳球极简专注钟 / 护眼提醒（流金外环进度、控制与温和提醒） | 已完成并验收通过（2026-11-30） |
| 第 4 轮 | P4-05～P4-06 | 「效率工具」面板标签、片段本持久化接口与 4 项开发微工具 | 已完成并验收通过（2026-11-30） |
| 第 5 轮 | P4-07 | 全量检查、本地测试包构建、安全核查与完整 macOS 人工验收 | 已完成并通过用户实机最终验收（2026-11-30） |

阶段门禁：

- 第 1～5 轮按顺序推进。`P4-07` 完成且用户明确确认之前，不得宣布第四阶段完成。
- 全屏空间叠加、无裁切右键菜单、专注钟视觉、微工具复制及系统 Dock/Cmd+Tab 切换行为必须由用户在真实系统确认。
- Phase 2 `Gate 2` 与 Phase 3 已验收状态继续如实独立保留。

---

## P4-01：Schema v1 数据模型扩展与片段本/全屏开关持久化（第 1 轮）

**状态：** [x] 已完成

**目标：** 将本地配置统一并安全扩展在 `schemaVersion: 1`，承载 `fullscreenOverlay` 布尔设置与 `snippets` 片段列表，平滑兼容本地已有的 `0～4` 开发配置并守住损坏/高版本不覆盖红线。

任务：

- [x] `src-tauri/src/model.rs`：将 `CURRENT_SCHEMA_VERSION` 统一设为 `1`（兼容读取本地早期 `0～4` 并归一化为 `1`）；新增 `SnippetEntry` 结构体（`id`、`title`、`content`、`tag: Option<String>`、`created_at`、`updated_at`，均带 `#[serde(rename_all = "camelCase", deny_unknown_fields)]`）；为 `IconConfig` 新增 `#[serde(default = "default_fullscreen_overlay")] pub fullscreen_overlay: bool`（默认 `true`）与 `#[serde(default)] pub snippets: Vec<SnippetEntry>`（默认空）。
- [x] 校验约束：校验 `SnippetEntry.id` 为 UUID 且全局不重复、`title` 非空且不超过 60 字符、`content` 非空且不超过 8192 字符、`tag` 可选且非空时不超过 24 字符、`created_at`/`updated_at` 为合法 RFC3339；损坏或版本 `> 4` 的配置原样保留不覆盖。
- [x] `src-tauri/src/storage.rs`：新增 `set_fullscreen_overlay(&self, enabled: bool)` 与受控片段增删改查询方法（原子写盘）。
- [x] 编写 Rust 单元测试覆盖：v1～v4 本地开发配置归一化到 `schemaVersion: 1` 的默认值（`fullscreenOverlay = true`、`snippets = []`）及原有应用/位置/显示方式/圆环风格保留；片段字段长度与非法 ID 校验；版本 `> 4` 与损坏 JSON 原样保留不覆盖。

验收：

- [x] `cargo test --offline --lib` 与 `cargo clippy --offline --lib` 通过。

依赖：Phase 3（已验收）。

---

## P4-02：`NSPanel` 全屏空间叠加与激活策略开关（第 1 轮）

**状态：** [x] 已完成并验收通过（2026-11-30）

**目标：** 使程序坞与悬浮球在默认模式下可悬浮叠加在原生全屏应用上方，并在「通用设置」提供「全屏空间可见」开关（`Accessory` ↔ `Regular`）。

任务：

- [x] 检查并启用 `objc2-app-kit` 所需特性（如 `NSPanel`、`NSResponder`、`NSApplication`、`NSRunningApplication`），确保不增加任何敏感权限声明。
- [x] `src-tauri/src/dock_window.rs` & `lib.rs`：
  - 将主窗口切换/配置为 `NSPanel`（附 `NonactivatingPanel` 行为、`NSStatusWindowLevel`、`CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`），避免点击面板或球体时将原生全屏应用强行切回桌面。
  - 启动时读取 `config.fullscreen_overlay`（默认 `true`），分别应用 `NSApplicationActivationPolicy::Accessory` 或 `NSApplicationActivationPolicy::Regular`；`Regular` 模式下若自身记录存在有效 `lastAppliedIconId`，仍同步运行期应用图标。
  - 新增受控命令 `get_fullscreen_overlay`、`set_fullscreen_overlay` 与 `quit_app`（仅触发自身受控退出）。
- [x] `src/types/models.ts`、`src/Dock.tsx`、`src/DockSettings.tsx` & `src/dock.css`：在「通用设置」增加「全屏空间可见」开关（附简短说明：开启后可悬浮在全屏应用上方，运行期间不在系统程序坞和 Cmd+Tab 中显示；关闭后恢复系统程序坞与 Cmd+Tab 图标），切换后立即生效并持久化。
- [x] 运行 `pnpm exec tsc --noEmit`、`pnpm build`、`node --experimental-strip-types src/dock-layout.test.ts`、`cargo test --offline --lib`、`cargo clippy --offline --lib`。

验收：

- [x] 前端类型检查、构建与后端测试通过。
- [x] 真实全屏空间叠加与 `Accessory` ↔ `Regular`（系统程序坞 / `Cmd+Tab` 切换）表现已于 2026-11-30 随 `P4-07` 实机验收通过。

依赖：`P4-01`。

### 第一轮验证记录（2026-11-27）

- `pnpm exec tsc --noEmit`：通过。
- `pnpm build`：通过（44 modules，`vite build` 236ms）。
- `node --experimental-strip-types src/dock-layout.test.ts`：通过（`dock-layout tests passed`）。
- `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（59 passed, 0 failed；含新增的 `model::tests::validates_snippets_fields_and_duplicate_ids`、`storage::tests::fullscreen_overlay_persists_with_existing_data_and_preserves_corrupt_config`、`storage::tests::snippet_crud_persists_validates_and_preserves_apps_and_corrupt_config`、`dock_window::tests::dock_panel_class_and_style_mask_toggle_nonactivating_panel`）。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（仅保留原有 6 项历史警告，新增/修改代码 0 警告）。
- 待人工验收（合并至 `P4-07`）：原生全屏应用空间上的悬浮叠加显示、点击悬浮球/面板不强制切回桌面，以及切换「全屏空间可见」后系统程序坞与 `Cmd+Tab` 图标显现/隐藏效果。

---

## P4-03：悬浮球去齿轮与统一右键菜单（第 2 轮）

**状态：** [x] 已完成并验收通过（2026-11-30）

**目标：** 移除悬浮球收起态与圆环展开态的右下角常驻齿轮，改为右键（或 Control+点击）阴阳球弹出完整、不被裁切的统一菜单；横条程序坞保留末侧齿轮并同步支持右键菜单。

任务：

- [x] `src/Dock.tsx`、`src/dock.css` & `src/dock-layout.ts`：移除悬浮球收起态与圆环中央的右下角 `GearButton` 渲染及相关绝对定位样式；清理 `src-tauri/src/dock_window.rs` 中不再用于悬浮球的齿轮碰撞偏移并更新对应 Rust 单测；`src/hooks/useWindowDrag.ts` 避开 `Control+左键` 触发拖拽。
- [x] 实现统一菜单交互（包含：专注钟快捷控制、效率工具、图标设置、通用设置、退出 Icon Manager）：
  - 在悬浮球收起态（仅 84×84px）或屏幕边缘触发右键 / Control+左键时，通过 Tauri `MenuBuilder` + `window.popup_menu`（原生 `NSMenu`，自动适配屏幕可见区域不被 84×84px 窗口裁切），点击由 `.on_menu_event` 派发 `dock-context-action` 或直接触发 `app.exit(0)`。
  - 选择「图标设置 / 效率工具 / 通用设置」可直接打开设置面板并定位到对应标签。
  - 选择「退出 Icon Manager」调用受控退出逻辑。
- [x] 横条程序坞模式保留末侧齿轮按钮（点击开关面板），同时支持右键齿轮或抓手区域呼出同一套快捷菜单。
- [x] 更新 `src/DockSettings.tsx` 支持从外部传入初始目标标签（`initialTab`）及运行期 `selectTab`（沿用未保存草稿保护）。
- [x] 运行 `pnpm exec tsc --noEmit`、`pnpm build`、`node --experimental-strip-types src/dock-layout.test.ts`、`cargo test --offline --lib`、`cargo clippy --offline --lib`。

验收：

- [x] 前端与后端检查通过。
- [x] 无齿轮界面与屏幕中心/四角边缘不裁切右键菜单已于 2026-11-30 随 `P4-07` 实机验收通过。

依赖：`P4-02`。

### 第二轮验证记录（2026-11-27）

- Rust 单测新增 `dock_window::tests::context_menu_spec_reflects_focus_states_and_sanitizes_labels`，验证 `Idle`/`Running`/`Paused`/`Completed` 菜单状态与时间标签过滤。
- 上述全部自动化检查并入 `P4-07` 全量检查通过。

---

## P4-04：阴阳球极简专注钟与护眼提醒（第 3 轮）

**状态：** [x] 已完成并验收通过（2026-11-30）

**目标：** 在不改变旋转阴阳球本体的前提下，为其外缘增加极细流金专注进度环、到点温和护眼提醒及右键/面板快速控制。

任务：

- [x] 创建轻量专注状态管理模块与测试（`src/utils/focusTimer.ts`、`src/utils/focusTimer.test.ts`、`src/hooks/useFocusTimer.ts`）：
  - 支持 `idle` / `running` / `paused` / `completed` 四种状态；预设 25 / 45 / 60 分钟与 1～180 分钟自定义；
  - 纯会话级运行态，未计时时零定时轮询，计时中以 1s 节拍更新，不写磁盘。
- [x] 更新 `src/components/YinYangBall.tsx`、`src/Dock.tsx` 与 `src/dock.css`：
  - 计时中与暂停态在阴阳球外缘渲染极细流金进度环（收起态与圆环中央同步），悬浮提示剩余时间；横条程序坞模式在抓手旁提供极简计时胶囊（`.dock-focus-pill`）。
  - 到点后停止倒计时，在悬浮球外缘/横条显示温和金光呼吸闪烁与不抢焦点的护眼轻提示（点击确认即清除）。
  - 严格遵循 `@media (prefers-reduced-motion: reduce)` 关闭闪烁动效，保留静态完成指示。
- [x] 将专注钟快捷项（开始 25/45/60 分钟、暂停/继续、结束、确认护眼提醒）接入右键菜单与「效率工具」顶部控制区。
- [x] 运行前端类型检查、构建、计时器纯逻辑测试及布局测试。

验收：

- [x] 所有自动化检查与 `src/utils/focusTimer.test.ts` 单测通过。
- [x] 进度环观感、护眼提醒与动效手感已于 2026-11-30 随 `P4-07` 实机验收通过。

依赖：`P4-03`。

### 第三轮验证记录（2026-11-27）

- `node --experimental-strip-types src/utils/focusTimer.test.ts`：通过（覆盖预设与自定义边界校验、暂停/恢复无漂移计时、完成与确认复位）。
- 用户视觉反馈定稿（2026-11-27）：按用户建议定稿为**与进度弧等宽的墨绿底环 + 单色暖金进度弧（`strokeWidth = 5.2`、`r = 48.8`）+ 头部闪烁的彩色半透明小光圈（流转彩边、双层扩散波纹与珠光核点）**，到点转为等宽单色护眼柔绿呼吸光环；球体窗口画布 `BALL_SIZE` 保持 `104×104` 预留 `16px` 边距不裁边，展开圆环最小半径 `RING_MIN_RADIUS = 92.0` 保证外圈图标不碰进度环；`parse_config` 兼容忽略早期测试写入的 `focusRingStyle` 字段。

---

## P4-05：片段本后端命令与数据测试（第 4 轮）

**状态：** [x] 已完成

**目标：** 提供受控的常用命令 / Prompt 片段本读写命令，严格限制为纯文本本地存储，无任何命令执行能力。

任务：

- [x] `src-tauri/src/snippets.rs` & `storage.rs`：实现受控命令 `list_snippets`、`create_snippet`、`update_snippet`、`delete_snippet`，在 `src-tauri/src/lib.rs` 注册并移除 `storage.rs` 临时 `allow(dead_code)`。
- [x] 所有输入经过严格长度、空值、控制字符过滤与 UUID 校验，原子写入 `config.json`；损坏或高版本配置下拒绝写入且保留原文件。
- [x] 编写 Rust 单元测试（`snippets::tests::snippets_commands_crud_validate_and_preserve_corrupt_or_future_configs`）覆盖片段新增、更新、删除、非法输入拒绝、损坏及高版本保留。

验收：

- [x] `cargo test --offline --lib` 与 `cargo clippy --offline --lib` 通过。

依赖：`P4-01`。

---

## P4-06：「效率工具」面板标签与 4 项开发微工具（第 4 轮）

**状态：** [x] 已完成并验收通过（2026-11-30）

**目标：** 在同窗口面板新增「效率工具」标签，上线时间戳、编解码/格式化、片段本、UUID & 颜色转换 4 项高频纯本地开发微工具。

任务：

- [x] `src/DockSettings.tsx`：顶部标签栏扩展为「图标设置 / 效率工具 / 通用设置」（支持键盘左右方向键在三者间循环切换，保持未保存图标编辑草稿的离开确认保护）。
- [x] 新增纯逻辑工具模块（`src/utils/devTools.ts`）与测试文件（`src/utils/devTools.test.ts`）：
  - 时间戳与日期互转（秒/毫秒自动识别与手动单位切换、本地/UTC/ISO 8601 输出）；
  - JSON 美化/压缩与行列错误定位、完整 UTF-8 Base64（含 Base64URL）编解码、URL 编解码、JWT Header/Payload 本地解码（附“仅在本地解码查看，不验证签名与有效性”提示及 `exp`/`iat`/`nbf` 时间转换）；
  - UUID v4 单个/批量生成（大小写/连字符配置）与 HEX / RGB(A) / HSL(A) 双向实时转换。
- [x] 构建「效率工具」标签界面（`src/DeveloperTools.tsx`、`src/catalog.ts` 与 `src/dock.css`）：
  - 集成专注钟控制条 + 分栏式 4 项开发微工具；
  - 接入片段本增删改（带删除确认）搜索与点击即复制（调用受控片段命令，不引入外部网络或 Shell 接口）。
- [x] 运行 `pnpm exec tsc --noEmit`、`pnpm build`、`node --experimental-strip-types src/utils/devTools.test.ts` 与布局测试。

验收：

- [x] 类型检查、前端构建与全部纯函数单元测试通过。
- [x] 面板交互与一键复制已于 2026-11-30 随 `P4-07` 实机验收通过。

依赖：`P4-04`、`P4-05`。

### 第四轮验证记录（2026-11-27）

- `node --experimental-strip-types src/utils/devTools.test.ts`：通过（覆盖时间戳互转、JSON 美化/压缩与报错、中文+Emoji UTF-8 Base64 / Base64URL、URL 编解码、JWT 本地解码、UUID v4 格式、HEX/RGB/HSL 转换）。
- `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（61 passed, 0 failed）。

---

## P4-07：全量核查、打包与第四阶段完整人工验收（第 5 轮）

**状态：** [x] 已完成并通过用户实机最终验收（2026-11-30）

**目标：** 完成全量自动化检查与本地 ad hoc 签名打包，执行资源/权限/二进制安全扫描，并输出第四阶段完整实机验收清单供用户最终确认。

任务：

- [x] 运行全量检查：`pnpm exec tsc --noEmit`、`pnpm build`、`node --experimental-strip-types` 全部 3 组前端测试（`src/dock-layout.test.ts`、`src/utils/focusTimer.test.ts`、`src/utils/devTools.test.ts`）、`cargo test --offline --lib`（61 passed）、`cargo clippy --offline --lib`（0 新增警告）。
- [x] 构建新的本地 ad hoc 签名测试包 `src-tauri/target/release/bundle/macos/Icon Manager P4-07.app`（保留 `Icon Manager P3-23.app` 对照），验证 `codesign --verify --deep --strict`、包内资源一致性（74 张内置 PNG、最新版 `icon.icns` 字节一致）及 `Info.plist` / 二进制安全扫描（仅含 `NSAppBundlesUsageDescription`，0 禁止字符串）。
- [x] 输出符合 `docs/PRD-PHASE4.md` 第 7 节的完整实机验收清单供用户最终确认。
- [x] 用户已于 2026-11-30 明确确认全部功能实机验收通过，可将当前版本作为第一版。

验收：

- [x] 新测试包通过构建、签名与安全核查。
- [x] 用户在真实 macOS 上完成 `docs/PRD-PHASE4.md` 第 7 节全部验收并明确确认（2026-11-30 用户已明确确认验收通过）。

依赖：`P4-03`、`P4-04`、`P4-06`。

### 第五轮检查与打包记录（2026-11-27）

- `pnpm exec tsc --noEmit`：通过。
- `pnpm build`：通过（48 modules，`vite build` 268ms）。
- 前端单测：`src/dock-layout.test.ts`、`src/utils/focusTimer.test.ts`、`src/utils/devTools.test.ts` 全部通过（另已核实旧 `focus-flame` / `focus-spark` / `focus-progress-flow` 等残留选择器已清理，`OLD_SELECTORS_CLEAN`）。
- `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（61 passed, 0 failed；本次仅修改前端专注环视觉文件，未改动 Rust 源码，延用上一轮完整通过结果）。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（0 新增警告，仅保留原有 6 项历史警告；本次未改动 Rust 源码）。
- `pnpm build:local`：构建成功（`vite build` 212ms，Rust release 编译 1m 35s，生成 ad hoc 签名包，已按等宽墨绿底环 + 单色暖金弧 + 头部彩色半透明闪烁小光圈重编更新），复制为 `src-tauri/target/release/bundle/macos/Icon Manager P4-07.app`（`Icon Manager.app` 81.53 MiB，`Icon Manager P4-07.app` 目录 `82M`，保留 `Icon Manager P3-23.app`）。
- 签名与包内安全核查：
  - `codesign --verify --deep --strict --verbose=2`：通过（`valid on disk`、`satisfies its Designated Requirement`）。
  - `plutil -lint` & `plutil -p`：`Info.plist` 格式正常，仅声明 `NSAppBundlesUsageDescription`，未新增辅助功能、屏幕录制、自动化、完全磁盘访问或后台登录项。
  - 资源核查：`Contents/Resources/icon.icns` 与 `src-tauri/icons/icon.icns` 一致；内置图标目录共 74 张 PNG（与源码 `src-tauri/resources/builtin-icons` 一致）。
  - 二进制字符串扫描：`killall`、`lsregister`、`com.apple.dock`、`osascript`、`AuthorizationExecuteWithPrivileges`、`LaunchAgents`、`LaunchDaemons` 均为 0 匹配（`FORBIDDEN_STRINGS_NONE`）。

---

## 执行说明

开始第四阶段开发时：

1. 阅读 `AGENTS.md`、`docs/PRD-PHASE4.md` 和本文件。严格遵守最小权限与零敏感系统权限红线，不请求辅助功能/屏幕录制/自动化权限，不引入后台剪贴板监听或 Shell 命令执行。
2. 每次只执行一轮（第 1 轮 `P4-01`～`P4-02` → 第 2 轮 `P4-03` → 第 3 轮 `P4-04` → 第 4 轮 `P4-05`～`P4-06` → 第 5 轮 `P4-07`），完成后执行适用测试、更新文档并停止。
3. 窗口、全屏空间叠加、无裁切右键菜单和动效未由用户在真实 macOS 看过之前，不得标记为验收通过。
