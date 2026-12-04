# Icon Manager — v1.2 优化与功能延伸方案

> 版本：v1.0  
> 日期：2026-12-04  
> 基线提交：`4d78254 release: v1.1.0`  
> 状态：已全部验收通过并发布 v1.2.0（用户确认于 2026-12-04）  
> 关联文档：[PRD.md](PRD.md) · [PRD-KEYSTROKE-ORBIT.md](PRD-KEYSTROKE-ORBIT.md) · [OPTIMIZATION.md](OPTIMIZATION.md) · [OPTIMIZATION-KEY-ORBIT.md](OPTIMIZATION-KEY-ORBIT.md) · [AGENTS.md](../AGENTS.md)  
> 执行规则：沿用 `AGENTS.md` 的单轮执行、真实验证与安全约束，每次只实施一轮；本文件经用户 2026-12-04 确认，对既有 PRD 作以下最小范围修订：  
> - `PRD.md` 中「图标只支持 PNG / ICNS」扩展为本文 `N-1` 所列格式；  
> - `PRD-KEYSTROKE-ORBIT.md` 中「每键独立字形、省去组合键框」在 `K-6` / `K-7` 开关打开时例外，开关默认关闭，关闭时原验收标准不变。

本方案汇总对 `v1.1.0` 仓库的全面代码审查结论，以及用户于 2026-12-04 确认的下一版优化范围：**修复既有状态显示与按键映射遗漏、完善设置页忠实预览与图标展示交互、补充按键环绕的过滤/排除/尺寸时长与可选合并显示，并延伸支持更多图片格式及非后台的应用更新提醒。**

---

## 1. 范围总表

| 分类 | 编号 | 内容 | 优先级 | 状态 |
| --- | --- | --- | --- | --- |
| 修复 | B-1 | 列表状态漏掉「已选中新图标、尚未应用」 | 高 | 已通过 |
| 修复 | B-2 | 图标库标出「上次应用」的图标 | 高 | 已通过 |
| 修复 | B-3 | 按键显示补齐 F1～F12 / Home / End / PgUp / PgDn | 高 | 已通过 |
| 修复 | B-4 | 说明横条模式不显示按键 | 高 | 已通过 |
| 修复 | B-5 | 设置页预览改为忠实于原图 | 高 | 已通过 |
| 图标展示 | I-1 | 大图预览（Finder 效果） | 中 | 已通过 |
| 图标展示 | I-2 | 留白提示与「生成规范副本」 | 中 | 已通过 |
| 图标展示 | I-3 | 图标卡片悬停操作 | 中 | 已通过 |
| 图标展示 | I-4 | 应用列表搜索与筛选 | 中 | 已通过 |
| 图标展示 | I-5 | 批量应用前确认名单 | 中 | 已通过 |
| 按键显示 | K-1 | 显示范围过滤 | 中 | 已通过 |
| 按键显示 | K-2 | 按应用排除 | 中 | 已通过 |
| 按键显示 | K-3 | 字号与停留时长 | 中 | 已通过 |
| 按键显示 | K-4 | 安全输入静默提示 | 中 | 已通过 |
| 按键显示 | K-5 | 输入法切换提示 | 中 | 已通过 |
| 按键显示 | K-6 | 合并组合键 | 中 | 已通过 |
| 按键显示 | K-7 | 合并连按 | 中 | 已通过 |
| 新功能 | N-1 | 支持更多图片格式 | 中 | 已通过 |
| 新功能 | N-2 | 应用更新提醒 | 中 | 已通过 |

---

## 2. 分项详细说明

### 2.1 修复项（`B-1` ～ `B-5`）

#### `B-1`：列表状态漏掉「已选中新图标、尚未应用」

- **现状：** [AppListPage.tsx `AppStatus`](../src/pages/AppListPage.tsx#L639-L665) 优先判断 `lastAppliedIconId`，行内副标题文字（[AppListPage.tsx#L424-L430](../src/pages/AppListPage.tsx#L424-L430)）也是同一顺序。用户应用过图标 A 后，再选中图标 B，行首依然只显示「上次应用」，看不出有一项待应用的改动。
- **任务：**
  - [x] 修改 `AppStatus` 判断顺序：优先判断 `selectedIconId && selectedIconId !== lastAppliedIconId`，渲染新的待应用状态「已选中新图标 · 未应用」（独立强调色 pill）；随后依次判断「上次应用」→「已选中 · 未应用」→「未选择图标」。
  - [x] 同步调整行内副标题（`app-state-text`）的判断顺序。
  - [x] 当条目处于待应用状态（未应用或已选新图标未应用）时，为行内「应用」按钮增加视觉强调样式。
- **涉及文件：** `src/pages/AppListPage.tsx`、`src/index.css`。
- **验收：** 对某应用先应用图标 A，再选中图标 B，行首状态变为「已选中新图标 · 未应用」；点击「应用」后变回「上次应用」。

#### `B-2`：图标库标出「上次应用」的图标

- **现状：** [AppListPage.tsx `IconChoice`](../src/pages/AppListPage.tsx#L667-L743) 仅展示「已选中」的右上角勾选标记，未标出哪张图标是「上次成功应用」，未满足 `AGENTS.md` §6.1 对「已保存 / 当前选中 / 上次成功应用」三态区分的要求。
- **任务：**
  - [x] 向 `IconChoice` 传入 `applied={app.lastAppliedIconId === icon.id}`。
  - [x] 为 `lastAppliedIconId` 命中的卡片增加金色「上次应用」角标，置于左下角，与右上角的选中勾选标记错开不遮挡。
  - [x] 在卡片 `title` 与 `aria-label` 中完整反映当前状态（已选中 / 上次应用 / 已选中且为上次应用）。
- **涉及文件：** `src/pages/AppListPage.tsx`、`src/index.css`。
- **验收：** 选中图标与上次应用图标为同一张时，卡片同时呈现两个标记互不遮挡；为两张不同图标时，各自清晰标出对应标记。

#### `B-3`：按键显示补齐 `F1`～`F12` / `Home` / `End` / `PgUp` / `PgDn`

- **现状：** [key_orbit_input.rs `special_glyph_for_keycode`](../src-tauri/src/key_orbit_input.rs#L469-L481) 目前只映射了回车、`⇥`、`␣`、`⌫`、`⎋`、`⌦` 和四个方向键。`OPTIMIZATION-KEY-ORBIT.md` 中 `KO-I4` 记载覆盖 `F1`～`F12`，与实际源码不符。
- **任务：**
  - [x] 在 `special_glyph_for_keycode` 补齐键码映射：
    - `F1`（`0x7A`）、`F2`（`0x78`）、`F3`（`0x63`）、`F4`（`0x76`）、`F5`（`0x60`）、`F6`（`0x61`）、`F7`（`0x62`）、`F8`（`0x64`）、`F9`（`0x65`）、`F10`（`0x6D`）、`F11`（`0x67`）、`F12`（`0x6F`）→ 分别显示 `F1` … `F12`；
    - `Home`（`0x73`）→ `↖`、`End`（`0x77`）→ `↘`、`PageUp`（`0x74`）→ `⇞`、`PageDown`（`0x79`）→ `⇟`。
  - [x] 将上述键码同步加入 `is_shift_preserving_special`。
  - [x] 在前端 [key-orbit-layout.ts `ACTION_GLYPHS`](../src/key-orbit-layout.ts#L54) 同步加入 `F1`～`F12`、`↖`、`↘`、`⇞`、`⇟`，并确保多字符功能键（`F10`～`F12` 等）弧距计算和字面边距不拥挤。
  - [x] 补充 Rust 与 TS 单元测试，并将 [key_orbit_input.rs#L750](../src-tauri/src/key_orbit_input.rs#L750) 原有「把 `F1` 视为无映射」的测试改用另一个真正无映射的键码（例如未使用键码 `0xFF`）。
- **Known limitation（不算缺陷）：** Mac 笔记本顶排功能键默认发送亮度、音量等媒体控制事件（系统定义事件而非 `keyDown`），仅在按住 `fn` 或系统设置启用「将 F1、F2 等键用作标准功能键」时触发 `F1`～`F12` 显示。
- **涉及文件：** `src-tauri/src/key_orbit_input.rs`、`src/key-orbit-layout.ts`、`src/key-orbit-layout.test.ts`、`src/key-orbit.css`。
- **验收：** 单测全过；实机按住 `fn` + `F1`～`F12` 及 `Home`/`End`/`PgUp`/`PgDn` 时轨道正常显示对应字符。

#### `B-4`：说明横条模式不显示按键

- **现状：** [dock_window.rs#L415](../src-tauri/src/dock_window.rs#L415) 仅在 `DockView::Ball` 与 `DockView::BallSettings` 下定位按键环绕浮层；横条程序坞模式下不显示按键为预期行为，但设置页与 README 均未说明，用户切到横条模式后易误以为功能失效。
- **任务：**
  - [x] 只调整文案与提示，**不新增横条按键显示**。
  - [x] 在 [DockSettings.tsx#L397](../src/DockSettings.tsx#L397) 的「显示按键」说明中补充：「仅在悬浮球收起时显示，横条程序坞模式下不显示」。
  - [x] 当当前显示方式为横条（`dock`）且「显示按键」开关处于开启状态时，在设置卡片内显示一行提示：「当前为横条模式，切换到悬浮球后显示按键」。
  - [x] 在 `README.md` 的「按键环绕（显示按键）」说明中同步补一句适用模式说明。
- **涉及文件：** `src/DockSettings.tsx`、`README.md`。
- **验收：** 切到横条模式并开启「显示按键」时，能在设置卡片直接看到文字说明。

#### `B-5`：设置页预览改为忠实于原图

- **现状：** 设置页列表行首、图标库和编辑页目前复用 `F-4` 为程序坞「外圆内方」生成的紧裁缩略图（去实色底、裁掉透明边距）。而点「应用」写进 Finder 的是原图，导致「原图铺满」与「原图留有标准边距」的两张图标在设置页里看起来一样大，写入系统后却大小参差。
- **任务：**
  - [x] 在 Rust 端新增「忠实预览（faithful preview）」生成路径：按原图比例缩放到 `256×256` 透明正方形画布居中摆放，**不去底、不裁边**。
  - [x] 缓存到数据目录 `icons/previews/<存储文件名>.png`，复用 `icons/thumbs/` 的原子写盘、懒补生成、随图标删除与损坏重建策略。
  - [x] 计算并随预览一并返回 `contentRatio`（alpha > 16 主体包围盒长边 ÷ 画布边长），用于后续留白提示（`I-2`）。
  - [x] 设置页列表行首、图标库网格、编辑页预览改用忠实预览；程序坞横条、圆环与拖拽浮影继续使用紧裁缩略图（`icons/thumbs/`）以维持「外圆内方」统一观感。
- **涉及文件：** `src-tauri/src/thumbnail.rs`、`src-tauri/src/storage.rs`、`src-tauri/src/catalog.rs`、`src/catalog.ts`、`src/pages/AppListPage.tsx`、`src/pages/AppEditorPage.tsx`。
- **验收：** 一张白底铺满图与一张带透明边距图在设置页能一眼看出留白差异，与 Finder 一致；程序坞圆环与横条视觉不受影响。

---

### 2.2 图标展示与交互（`I-1` ～ `I-5`）

#### `I-1`：大图预览（Finder 效果）

- **现状：** 图标库与编辑页卡片只有 `82×82px` 小图，难以在应用前评估高分辨率细节与深浅壁纸下的轮廓对比。
- **任务：**
  - [x] 卡片新增「放大」操作按钮，且聚焦卡片按 `Space` 键可触发打开预览弹层，按 `Esc` 关闭。
  - [x] 弹层按需在内存生成 `512px` 忠实预览（不写入磁盘），支持浅色 / 深色双背景切换对比。
  - [x] 提供 `16 / 32 / 64 / 128 / 256` 多尺寸对比预览条，模拟 Finder 列表、大图标与程序坞呈现效果，并展示主体占比（`contentRatio`）。
- **涉及文件：** `src-tauri/src/thumbnail.rs`、`src-tauri/src/catalog.rs`、`src/catalog.ts`、`src/pages/AppListPage.tsx`、`src/pages/AppEditorPage.tsx`、`src/index.css`（按需拆出独立预览组件）。
- **验收：** 卡片点击放大或按空格打开弹层，可切换浅/深底查看各尺寸效果，按 `Esc` 关闭且不产生额外磁盘缓存。

#### `I-2`：留白提示与「生成规范副本」

- **现状：** 用户导入的无留白或过小图标直接写进 Finder 后，在系统程序坞或 Finder 中会显得比周边系统图标偏大或偏小，缺少事前提示与无损规整工具。
- **任务：**
  - [x] 基于 `B-5` 返回的 `contentRatio`，当 `contentRatio > 0.92`（几乎铺满）或 `contentRatio < 0.72`（明显偏小）时，在卡片上展示「偏大」或「偏小」提示标记，悬停说明「在程序坞里会和其他图标大小不一致」。
  - [x] 在 `I-1` 预览弹层内提供「生成规范副本」操作：
    - 将主体等比缩放到画布边长的 `83%`（与仓库内置素材规范比例一致），居中放到 `1024×1024` 透明正方形画布；
    - 原图完全不透明时，提供可勾选的「加系统圆角遮罩」（连续圆角，半径约为边长的 `22.37%`）；
    - 结果作为**新图标**追加到当前应用图标库，命名为「原名（规范）」，**原图保持不动**；
    - 仅由用户明确点击后执行，绝不自动改写或替换原图。
- **涉及文件：** `src-tauri/src/thumbnail.rs`、`src-tauri/src/catalog.rs`、`src/catalog.ts`、`src/pages/AppListPage.tsx`、`src/index.css`。
- **验收：** 对铺满图或小图显示相应提示；点击生成规范副本后图标库新增「xxx（规范）」，原图标完整保留，新图标应用到 Finder 后与系统图标尺寸协调。

#### `I-3`：图标卡片悬停操作

- **现状：** 当前图标库卡片只支持点击选中，重命名、删除必须进入编辑页，直接应用某一图标需先选中再回行头点击「应用」。
- **任务：**
  - [x] 图标卡片悬停（及键盘焦点可见）时显示 4 个紧凑操作按钮：放大（`I-1`）、重命名、删除、「应用此图标」。
  - [x] 「应用此图标」在同一次用户明确点击中完成「选中 + 应用」，不弹出二次确认，行为与行内「应用」按钮一致；按钮提示文案明确说明「会修改系统图标」。
  - [x] 删除当前已选中或上次应用的图标前弹出确认提示；确认删除后，同步按既有编辑页删除逻辑更新 `selectedIconId` / `lastAppliedIconId`。
  - [x] 后端新增单图标受控重命名与删除命令，严格校验 `appId` 与 `iconId` 的归属关系。
- **涉及文件：** `src-tauri/src/catalog.rs`、`src-tauri/src/lib.rs`、`src/catalog.ts`、`src/pages/AppListPage.tsx`、`src/index.css`。
- **验收：** 悬停可直接放大、改名、删除或一步应用该图标；删除当前选中/上次应用图标前有确认且状态更新一致。

#### `I-4`：应用列表搜索与筛选

- **现状：** 管理较多应用后，列表缺乏快速检索和按待处理状态过滤的手段。
- **任务：**
  - [x] 在列表面板头部增加搜索框（按应用名称与 `bundleId` 不区分大小写匹配）和筛选标签（Chip）：`全部`、`待应用`（`B-1`）、`应用已更新`（`N-2`）、`未选图标`。
  - [x] 本应用条目（`isSelf`）在满足当前筛选条件时始终置顶第一。
  - [x] 搜索或筛选无匹配结果时展示清晰空状态与一键重置筛选操作。
- **涉及文件：** `src/pages/AppListPage.tsx`、`src/index.css`。
- **验收：** 输入名称或 Bundle ID 实时过滤；切换各筛选标签准确命中，清空条件恢复全部列表。

#### `I-5`：批量应用前确认名单

- **现状：** 点击「全部应用」时确认框只提示通用说明，未列出本次具体会修改哪些应用，也不支持单次排除部分应用。
- **任务：**
  - [x] 批量应用确认弹层改为展示本次所有有已选图标的应用勾选列表（默认全选）；若存在 `N-2` 标记为「应用已更新」的条目，将其单独分组置顶展示。
  - [x] 仅对用户最终勾选的应用执行批量替换。
  - [x] 后端 `apply_all_managed_icons` 新增可选参数 `appIds: Option<Vec<String>>`：传入时逐个校验是否属于已登记应用并仅处理该子集；不传时保持原有行为兼容不变。
- **涉及文件：** `src-tauri/src/catalog.rs`、`src/catalog.ts`、`src/pages/AppListPage.tsx`、`src/components/ConfirmDialog.tsx`、`src/index.css`。
- **验收：** 取消勾选某几个应用后点击开始应用，仅勾选的应用发生替换并记录状态；全不选时不允许提交。

---

### 2.3 按键显示优化（`K-1` ～ `K-7`）

> 统一交互位置：`K-1`～`K-7` 的开关与参数控件均放置在「通用设置 → 显示按键」卡片内；所有新增持久化字段均须使用 `#[serde(default)]` 保证旧配置平滑兼容。

#### `K-1`：显示范围过滤

- **现状：** 仅支持开启/关闭显示按键，无法在录屏或演示打字时隐藏普通输入字符只展示快捷键。
- **任务：**
  - [x] 在设置卡片新增「显示范围」选项：`全部按键`（默认） / `仅快捷键与功能键`。
  - [x] 「仅快捷键与功能键」模式下，仅显示：带 `⌘` / `⌃` / `⌥` 的组合、修饰键单按，以及功能键 / 编辑键 / 导航键；不显示单独字母、数字、标点，也不显示 `Shift + 字符`。
  - [x] 过滤逻辑必须在 **Rust 端发出 IPC 事件之前**完成，保证被过滤的普通字符根本不进入 WebView，持久化至 `config.json`。
- **涉及文件：** `src-tauri/src/model.rs`、`src-tauri/src/key_orbit_input.rs`、`src-tauri/src/key_orbit_window.rs`、`src/DockSettings.tsx`。
- **验收：** 开启「仅快捷键与功能键」后在编辑器打字，屏幕完全无反应；按下 `⌘S`、`F5`、`←` 等立即正常展示。

#### `K-2`：按应用排除

- **现状：** 在密码管理器、即时通讯工具等隐私窗口输入普通文本时（未触发系统安全输入），按键仍会在桌面展示。
- **任务：**
  - [x] 在 `config.json` 中持久化排除应用名单（保存 `bundleId` 列表），设置面板支持通过选择 `.app` 添加与移除。
  - [x] Rust 端每次按键事件处理时读取 `NSWorkspace.sharedWorkspace().frontmostApplication()?.bundleIdentifier()`（无需任何新权限），命中排除名单时完全静默，处理优先级与安全输入一致。
- **涉及文件：** `src-tauri/src/model.rs`、`src-tauri/src/key_orbit_input.rs`、`src-tauri/src/key_orbit_window.rs`、`src/DockSettings.tsx`、`src/catalog.ts`。
- **验收：** 将测试应用加入排除名单并切到该应用前景打字，不显示任何按键且不发送事件；切回其他应用立即恢复。

#### `K-3`：字号与停留时长

- **现状：** 按键字号与停留时长（`LIFETIME = 2000ms` 等）硬编码在 [key_orbit_window.rs#L30-L34](../src-tauri/src/key_orbit_window.rs#L30-L34) 与 [key-orbit-layout.ts#L47-L52](../src/key-orbit-layout.ts#L47-L52)，高分屏录制或慢节奏演示难以调节。
- **任务：**
  - [x] 字号三档：`小（0.85）` / `中（1.0，默认）` / `大（1.2）`。Rust 端轨道半径 `RADIUS_X` / `RADIUS_Y` 与 `PADDING` 按同一系数同步缩放，前端字号通过 CSS 变量联动缩放。
  - [x] 停留时长三档：`1.5 秒` / `2 秒（默认）` / `3 秒`。Rust `LIFETIME` 与前端 `GLYPH_LIFETIME_MS`、`ORBIT_IDLE_MS`、`ORBIT_IDLE_FADE_MS`、`GLYPH_FADE_MS` 改由 `key-orbit-layout` 统一下发，空闲滑行退场按比例换算。
  - [x] 两项均持久化至 `config.json`，修改后立即生效并同步重新计算浮窗几何尺寸。
- **涉及文件：** `src-tauri/src/model.rs`、`src-tauri/src/key_orbit_window.rs`、`src/key-orbit-layout.ts`、`src/KeyOrbit.tsx`、`src/key-orbit.css`、`src/DockSettings.tsx`。
- **验收：** 切换小/中/大字号与不同停留时长后，轨道尺寸、字符大小及淡出节奏实时变化，重启保留配置。

#### `K-4`：安全输入静默提示

- **现状：** 焦点进入密码框或 `sudo` 等受保护输入（`IsSecureEventInputEnabled() != 0`）时，按键完全无显示，用户有时会误以为监听失效。
- **任务：**
  - [x] 在安全输入期间收到**第一次** `keyDown` 时，向轨道发出一个锁形提示字形（使用独立 SVG 图标或专用标记，不使用系统 emoji），提示已进入隐私保护静默；随后保持完全静默直至安全输入状态结束，绝不泄漏输入次数与敲击节奏。
  - [x] 若当前前台应用命中 `K-2` 排除名单，优先级高于安全输入提示，不发出锁提示。
- **涉及文件：** `src-tauri/src/key_orbit_input.rs`、`src-tauri/src/key_orbit_window.rs`、`src/KeyOrbit.tsx`、`src/key-orbit.css`。
- **验收：** 在系统密码框连续输入 8 个字符，仅首个按键时显示一次锁图标，后续敲击无任何闪烁、推进或计数变化。

#### `K-5`：输入法切换提示

- **现状：** 切换输入法后继续打字时，用户往往不知道当前处于英文还是中文/日文输入源。
- **任务：**
  - [x] 在开启显示按键期间，监听 `kTISNotifySelectedKeyboardInputSourceChanged` 分布式通知（纯输入源读取，无需新系统权限）。
  - [x] 输入源切换时读取 `kTISPropertyInputSourceLanguages` 首项语言代码并映射为一个提示字形：`zh` → `中`、`ja` → `あ`、`ko` → `한`，其余 → `A`。
- **Known limitation（须写进设置说明）：**
  1. 拼音/五笔输入法内部按 `Shift` 切换中英文通常不会触发系统输入源变化，因此检测不到（现有逻辑仍会显示单点 `⇧`）；
  2. 中文输入过程中，轨道上显示的是敲击的字母键位，而非输入法候选汉字。
- **涉及文件：** `src-tauri/src/key_orbit_input.rs`、`src/DockSettings.tsx`、`src/KeyOrbit.tsx`。
- **验收：** 通过系统快捷键（如 `⌃Space` / 地球键）切换中英或日语输入法时，轨道弹出对应 `中`/`あ`/`A` 提示字形。

#### `K-6`：合并组合键

- **现状：** `PRD-KEYSTROKE-ORBIT.md` 原定「每键独立字形、省去组合键框」。部分用户在录屏演示高频快捷键时希望以紧凑胶囊形态直接展示完整组合键。
- **任务：**
  - [x] 新增「合并组合键」开关（**默认关闭**；关闭时严格保持 `PRD-KEYSTROKE-ORBIT` 原行为）。
  - [x] 开启后：
    - 修饰键按下时不立即发出，待普通 `keyDown` 触发时合成为一个完整胶囊字形，修饰键按 Apple 标准顺序 `⌃` `⌥` `⇧` `⌘` 排列（如 `⌘C`、`⇧⌘A`）；
    - 单纯按下并松开修饰键（未配合其他键）时，在松开时单独发出该修饰键；
    - `Shift + 字符` 仍只显示最终字符，延续既有「选项 A」规则。
  - [x] 胶囊样式：外圈一道细胶囊边框，组合内的修饰键部分使用 `modifier` 配色，主键部分使用 `text` 配色。
  - [x] Rust 端在 `ModifierTapState` 扩展合并模式状态机，前端沿用现有按字形实际宽度分配弧距逻辑。
  - [x] 补充单元测试覆盖：`⌘C`、`⇧⌘A`、修饰键单按松开、`autorepeat` 与安全输入清空状态。
- **涉及文件：** `src-tauri/src/model.rs`、`src-tauri/src/key_orbit_input.rs`、`src-tauri/src/key_orbit_window.rs`、`src/KeyOrbit.tsx`、`src/key-orbit.css`、`src/key-orbit-layout.ts`、`src/DockSettings.tsx`。
- **验收：** 关闭开关时逐键分离显示；打开开关后按 `Command+Shift+A` 显示一个 `⇧⌘A` 胶囊，单按 `Command` 松开显示 `⌘`。

#### `K-7`：合并连按

- **现状：** 连按方向键或退格键多次时，轨道会快速填满相同字符并将前面有效操作顶出。
- **任务：**
  - [x] 新增「合并连按」开关（**默认关闭**；关闭时严格保持「连按三次同一键出现三个独立字形」的原验收标准）。
  - [x] 开启后：在前端 `pushOrbitGlyph` 判断新入场字形是否与队首字形相同、时间间隔小于 `600ms` 且队首尚未进入退场；命中时不新增字形，在原字形右上角渲染 `×N` 计数角标，递增时播放轻微弹跳动效并重置该字形停留计时。
  - [x] 为 `pushOrbitGlyph` 补充前端单元测试（覆盖开启/关闭合并连按及超时断开场景）。
- **涉及文件：** `src-tauri/src/model.rs`、`src-tauri/src/key_orbit_window.rs`、`src/key-orbit-layout.ts`、`src/key-orbit-layout.test.ts`、`src/KeyOrbit.tsx`、`src/key-orbit.css`、`src/DockSettings.tsx`。
- **验收：** 关闭开关时连按 `↓` 三次显示 3 个独立 `↓`；打开开关后快速连按 5 次显示 `↓×5` 且不占满轨道。

---

### 2.4 新功能延伸（`N-1` ～ `N-2`）

#### `N-1`：支持更多图片格式

- **现状：** 目前仅接受 `.png` 与 `.icns`（[selection.rs#L166-L226](../src-tauri/src/selection.rs#L166-L226)、[catalog.ts#L191](../src/catalog.ts#L191)），用户手头的 `.jpg` / `.webp` / `.heic` / `.tiff` 素材需先手动转格式。
- **任务：**
  - [x] 扩展支持格式：`.jpg` / `.jpeg` / `.webp` / `.heic` / `.heif` / `.tiff` / `.tif`；明确**不支持 `.svg` 与 `.gif`**。
  - [x] 后端 `selection.rs` 先按扩展名识别，再严格校验魔数文件头（大小上限仍为 `8 MB`）：
    - JPEG：`FF D8 FF`；
    - WebP：`RIFF....WEBP`；
    - HEIC/HEIF：`ftyp` 品牌为 `heic` / `heix` / `mif1` / `msf1`；
    - TIFF：`II*\0` / `MM\0*`。
  - [x] 导入阶段通过 AppKit（`NSImage` → `NSBitmapImageRep`）统一转为 PNG：长边大于 `1024px` 时等比缩至 `1024px`，不放大；非正方形补成正方形透明画布，不裁切主体；写入数据目录为 `<uuid>.png`，**不修改用户原文件**。
  - [x] 原图长边小于 `512px` 时给出提示：「在 Finder 大图标下可能发糊」（允许继续导入）。
  - [x] 同步更新 `icon.rs` 解码校验、前端文件选择过滤器（`catalog.ts`）、`iconNameFromFile` 正则（[catalog.ts#L222](../src/catalog.ts#L222)）、拖放过滤 `useFileDrop.ts`、编辑页草稿预览以及所有「PNG 或 ICNS」提示文案。
  - [x] 补充 Rust 单元测试：每种新格式至少一个由 AppKit 生成的合法小样本校验通过，且伪造扩展名文件被明确拒绝。
- **涉及文件：** `src-tauri/src/selection.rs`、`src-tauri/src/storage.rs`、`src-tauri/src/icon.rs`、`src-tauri/src/catalog.rs`、`src/catalog.ts`、`src/hooks/useFileDrop.ts`、`src/pages/AppEditorPage.tsx`、`src/pages/AppListPage.tsx`。
- **验收：** 拖入或选择 JPG / WebP / HEIC / TIFF 均能正常预览并导入，伪造后缀被拒绝，小图出现清晰度提示，应用到 Finder 图标边缘清晰。

#### `N-2`：应用更新提醒

- **现状：** 当被管理的第三方应用本身升级版本后，macOS 会覆盖其 `.app` bundle 上的自定义图标，但 Icon Manager 仍显示「上次应用」记录，用户难以察觉。
- **任务：**
  - [x] 在 `AppEntry` 增加 `#[serde(default, skip_serializing_if = "Option::is_none")] pub last_applied_app_version: Option<String>`。
  - [x] 单次应用或批量应用成功时，复用 [catalog.rs `read_bundle_metadata`](../src-tauri/src/catalog.rs#L1011-L1024) 读取目标 `Info.plist` 中的 `CFBundleShortVersionString` 与 `CFBundleVersion`，格式化为 `1.2.3 (456)`（缺失其一时降级为单段）写入 `lastAppliedAppVersion`；恢复默认图标时同步清空该字段。
  - [x] 新增受控命令 `check_managed_app_versions`：**仅在用户打开「图标设置」页面时由前端主动调用一次**，绝不后台轮询或定时检查。对比所有已应用且可读到版本号的应用（开发模式本应用跳过），若当前版本与 `lastAppliedAppVersion` 不同则标记为「应用可能已更新」；读不到版本号时不作误判。
  - [x] UI 展示（文案一律使用「可能」）：
    - 行首 status pill 显示「应用已更新 · 建议重新应用」，悬停提示「上次应用时版本 X，当前版本 Y，更新可能重置了自定义图标」；
    - 列表顶部显示汇总提示条「N 个应用可能需要重新应用」，点击直接打开 `I-5` 批量确认名单，并默认仅勾选这些已更新应用；
    - 单行提供「忽略」按钮：仅将记录的 `lastAppliedAppVersion` 刷新为当前版本，不修改系统文件。
- **涉及文件：** `src-tauri/src/model.rs`、`src-tauri/src/catalog.rs`、`src-tauri/src/lib.rs`、`src/types/models.ts`、`src/catalog.ts`、`src/pages/AppListPage.tsx`、`src/index.css`。
- **验收：** 通过修改指定测试 `.app` 副本的 `Info.plist` 版本号重新打开「图标设置」，列表正确提示「应用已更新 · 建议重新应用」，点击「忽略」或重新应用后提示消除。

---

## 3. 已知风险与限制

1. **配置字段向前兼容性：** `IconConfig` 与 `AppEntry` 结构体均带有 `#[serde(deny_unknown_fields)]`。新字段写入本地 `config.json` 后，若用户主动降级回 `v1.1.0` 旧版本，旧版本会认为配置包含未知字段（安全策略会原样保留配置文件不破坏，但无法解析读取）。此行为与既有 `keyOrbitTheme` 一致，需在正式发布说明中提示。
2. **输入法内部切换检测限制（`K-5`）：** 拼音等输入法内部通过 `Shift` 切换中英文状态不触发系统级 `TIS` 输入源变更事件，无法被检测到，且输入中文时轨道仅能呈现所敲击的英文字母按键。
3. **顶排媒体键不显示（`B-3`）：** 笔记本默认亮度/音量等功能键走系统媒体控制事件而非标准键盘事件，未按住 `fn` 时不会显示。
4. **版本号变化不等同于图标必然被重置（`N-2`）：** 仅通过版本号比对提示，可能存在部分增量更新未重置图标或覆盖安装未改版本号的情况，因此界面交互均以「可能」提示并提供「忽略」入口。

---

## 4. 暂不处理

以下内容经评估或用户确认，不纳入本版迭代范围：

- **鼠标点击可视化**：用户明确否决，不扩展鼠标事件监听。
- **横条模式按键显示**：产品设定横条模式不显示按键，仅做文字说明（见 `B-4`）。
- **按键独立位置模式**：不新增脱离悬浮球位置的独立按键条。
- **图标库导出 / 导入与历史版本一键回退**：暂不做迁移包与多版本历史栈。
- **图标库内拖拽排序**：避免扩大列表交互复杂度。
- **并发只锁住正在操作的那一行**：多行并发修改配置写入 `config.json` 存在读-改-写竞态覆盖风险，维持安全互斥锁定。
- **SVG / GIF 导入**：暂不支持矢量与动图。
- **工程杂项**：`package.json` `test` 脚本、全局 lint / format、收紧 CSP（`csp: null`）暂维持现状。

---

## 5. 执行轮次

遵守 `AGENTS.md` 单轮执行原则，每次开发只执行下表中的一轮，完成后运行对应检查并汇报：

| 轮次 | 包含任务 | 核心交付 |
| --- | --- | --- |
| **第 1 轮** | `B-1`～`B-4` | 修复行首待应用状态、图标库「上次应用」角标、补全 `F1`～`F12`/导航键映射、补充横条模式说明 |
| **第 2 轮** | `B-5`、`I-1`、`I-2` | 设置页 `icons/previews/` 忠实预览与 `contentRatio`、512px 双底色多尺寸大图弹层、留白提示与「生成规范副本」 |
| **第 3 轮** | `I-3`、`I-4` | 图标卡片悬停 4 项操作（含一步应用）、列表名称/Bundle ID 搜索与状态筛选 Chip |
| **第 4 轮** | `N-1` | 支持 JPG / WebP / HEIC / TIFF 魔数校验与 AppKit 转 PNG 导入（含小图清晰度提示与测试） |
| **第 5 轮** | `N-2`、`I-5` | 打开设置页比对应用版本提醒（含忽略）与批量应用前可勾选确认名单 |
| **第 6 轮** | `K-1`～`K-3` | 按键显示范围后端过滤、按前景应用 Bundle ID 排除名单、三档字号/轨道缩放与三档停留时长 |
| **第 7 轮** | `K-4`～`K-7` | 安全输入首次锁提示、输入源切换语言提示、可选「合并组合键」胶囊与可选「合并连按 ×N」计数 |
| **第 8 轮** | 打包与验收 | 执行 `pnpm build:local`、签名与 `Info.plist` 安全扫描，由用户在真实 macOS 上逐项完成第 6 节验收 |

每轮开发结束后至少执行适用检查：

```bash
pnpm exec tsc --noEmit
pnpm build
node --experimental-strip-types src/dock-layout.test.ts
node --experimental-strip-types src/key-orbit-layout.test.ts
node --experimental-strip-types src/utils/focusTimer.test.ts
node --experimental-strip-types src/utils/devTools.test.ts
node --experimental-strip-types src/utils/updaterState.test.ts
cd src-tauri && cargo test --offline --locked --lib && cargo clippy --offline --locked --lib
```

涉及界面显示、系统图标替换与全局键盘行为的项目，必须由用户在真实 macOS 实机确认后才能标记最终验收通过。

---

## 6. 实机验收清单

全部轮次完成并构建本地包后，用户已于 2026-12-04 确认以下 16 项实机验收全部通过：

- [x] 1. 应用图标 A 后再选中图标 B，行首准确显示「已选中新图标 · 未应用」，图标库同时正确区分「已选中」与「上次应用」角标。
- [x] 2. 按住 `fn` 键（或标准功能键模式）测试 `F1`～`F12` 及 `Home`/`End`/`PgUp`/`PgDn`，按键轨道均能清晰显示对应符号。
- [x] 3. 切到横条程序坞且开启显示按键时，通用设置面板清楚显示「当前为横条模式，切换到悬浮球后显示按键」说明。
- [x] 4. 在设置页对比铺满方图与留白规范图，缩略图与 Finder 实际比例一致，而程序坞圆环与横条仍保持「外圆内方」整齐边框。
- [x] 5. 卡片点击放大或按空格顺利弹出 512px 预览窗，切换浅/深背景与多尺寸预览正常，按 `Esc` 关闭。
- [x] 6. 对偏大/偏小图标点击「生成规范副本」后生成新图标并保留原图，将规范副本应用到系统后在程序坞中大小与周边图标协调。
- [x] 7. 图标卡片悬停操作（放大、重命名、删除、应用此图标）均正常工作，删除正在使用/选中的图标有二次确认。
- [x] 8. 列表搜索框按名称或 Bundle ID 检索及 4 个状态筛选 Chip 正确过滤且本应用置顶。
- [x] 9. 点击「全部应用」弹出带勾选框的应用名单，取消勾选部分应用后仅对勾选项目执行替换。
- [x] 10. 分别导入 JPG、WebP、HEIC、TIFF 图片与伪造后缀错误文件，合法图导入并应用到 Finder 清晰，低分辨率小图出现提醒。
- [x] 11. 复制一个测试 `.app` 副本应用图标后手动修改其 `Info.plist` 版本号，重开「图标设置」触发「应用已更新 · 建议重新应用」及顶部汇总，验证「忽略」与批量重应用流程（仅限用户指定测试 `.app`）。
- [x] 12. 开启「仅快捷键与功能键」或将某应用加入排除名单后打字，被过滤或被排除的普通字符完全不会出现在按键浮层中。
- [x] 13. 切换三档字号与三档停留时长，轨道大小、文字清晰度及滑行淡出节奏符合预期。
- [x] 14. 焦点切入系统或浏览器密码框连续敲击时，仅在首个按键出现一次锁形图标提示，后续完全静默。
- [x] 15. 使用系统快捷键切换中/英/日文输入源时，轨道正确闪现 `中` / `A` / `あ` 提示。
- [x] 16. 开启「合并组合键」与「合并连按」时，`⇧⌘A` 呈胶囊状、连按显示 `×N` 计数；关闭两个开关后，完整恢复 `PRD-KEYSTROKE-ORBIT` 逐键独立展示原行为。

---

## 7. 记录

- 2026-12-04：完成 `v1.1.0` 代码审查并整理本优化方案。用户确认：横条模式不显示按键是预期行为，只加说明；纳入合并显示；不做鼠标点击可视化；功能延伸只纳入应用更新提醒与更多图片格式。
- 2026-12-04：按 8 轮规划完成全部代码实现与本地发布打包（`B-1`～`B-5`、`I-1`～`I-5`、`K-1`～`K-7`、`N-1`～`N-2`）：
  - 全套前端检查通过：`pnpm exec tsc --noEmit`、`pnpm build`（59 modules）、5 组 Node 单元测试（`dock-layout`、`key-orbit-layout`、`focusTimer`、`devTools`、`updaterState`）全数通过；
  - 全套 Rust 检查通过：`cargo test --offline --locked --lib`（91 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告，仅保留 6 条历史提示）；
  - 本地打包与安全核查通过：`CARGO_NET_OFFLINE=true pnpm build:local` 生成 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.34 MiB` / `11764 KB`，ad-hoc 签名），`codesign --verify --deep --strict --verbose=2` 通过（`valid on disk`、`satisfies its Designated Requirement`），`plutil -lint` / `plutil -p` 确认仅含 `NSAppBundlesUsageDescription` 且无 `NSAccessibility` / `NSScreenCapture`，源码安全检索未发现 `killall`、`lsregister`、`osascript`、`LaunchAgents`、`LaunchDaemons` 或 `sudo`；
  - 第 6 节实机验收清单尚待用户在真实 macOS 环境逐项确认。
- 2026-12-04（发布 `v1.2.0`）：用户确认第 6 节全部 16 项实机验收通过，版本升级为 `1.2.0`：
  - `pnpm exec tsc --noEmit`、`pnpm build`（59 modules，295ms）、5 组 Node 单元测试全数通过；
  - `cargo test --offline --locked --lib`（91 passed, 0 failed）、`cargo clippy --offline --locked --lib`（0 新增警告）通过；
  - `CARGO_NET_OFFLINE=true pnpm build:local` 生成 `v1.2.0` 本地包 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.34 MiB` / `11764 KB`，ad-hoc 签名），`codesign --verify --deep --strict --verbose=2` 通过，`plutil -lint` / `plutil -p` 确认版本号为 `1.2.0`。
