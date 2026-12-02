# Icon Manager — 按键环绕（Key Orbit）优化与实机监听升级方案

> 版本：v1.0  
> 日期：2026-12-02  
> 基线提交：`e5ef8d6`（含原型提交 `1fa8700 feat: add floating keystroke orbit preview`）  
> 关联文档：[PRD-KEYSTROKE-ORBIT.md](PRD-KEYSTROKE-ORBIT.md) · [PRD-PHASE4.md](PRD-PHASE4.md) · [AGENTS.md](../AGENTS.md)  
> 执行规则：沿用 `AGENTS.md` 的单轮执行、真实验证与安全约束；本轮仅作为已确认基线方案，每次实施只执行第 4 节中的一轮，其中涉及 macOS「输入监控（Input Monitoring）」权限的第 4 轮须在开工前由用户再次明确确认。

本方案汇总了对 `KeyOrbit` 应用内原型（`KO-01`）的代码审查结论，以及用户已确认的产品演进方向：**去掉临时输入预览，补齐窗口边界与贴边自然裁切、3D 后弧遮挡、特殊字符分级放大与浅色背景可读性，打通键盘输入自动收起展开圆环的交互，并分阶段安全接入 macOS 只读全局输入监控。**

---

## 1. 优化范围总览

| 分类 | 编号 | 内容 | 优先级 | 状态 |
| --- | --- | --- | --- | --- |
| 窗口与边界 | KO-W1 | 空闲防抖隐藏原生窗口（动画清空后延迟 3～5 秒无输入再 `orderOut`） | 高 | 已实现，待实机验收 |
| 窗口与边界 | KO-W2 | 贴边自然裁切与屏幕定位修复（保住最小轨道半径不压球、裁剪至当前 `screen.frame()`、修复 `key_orbit_anchor` 无回退） | 高 | 已实现，待实机验收 |
| 窗口与边界 | KO-W3 | 窗口边距与全屏属性补齐（扩充 `PADDING`、补 `setFloatingPanel`/`Stationary`、同步 `set_fullscreen_overlay`、避让设置面板） | 高 | 已实现，待实机验收 |
| 窗口与边界 | KO-W4 | 光雾透明度数学修复（`[0, 1]` 钳制 + 淡出中途恢复打字平滑接续） | 中 | 已实现，待实机验收 |
| 样式与视觉 | KO-V1 | 后弧字形 3D 球体遮挡 + 专注钟进度环联动避让 | 高 | 已实现，待实机验收 |
| 样式与视觉 | KO-V2 | 特殊字符与修饰键分级放大加醒目（完整 `36px` 细光环 + 入场扫光 + 双段流光） | 高 | 已实现，待实机验收 |
| 样式与视觉 | KO-V3 | 浅色背景可读性加固（暗烟墨弥散底衬）& 光弧切片/裁边细节抛光 | 中 | 已实现，待实机验收 |
| 样式与视觉 | KO-V4 | 进阶微交互（按住修饰键蓄能微光、组合快捷键节奏与入场星尘） | 低（按需） | 待实施 |
| 交互与监听 | KO-I1 | 移除临时预览输入框，将开关状态提升至全局并接入阴阳球右键菜单 | 高 | 已实现，待实机验收 |
| 交互与监听 | KO-I2 | 键盘输入时自动收起悬浮球展开圆环（严格保护设置面板与排序状态） | 高 | 已实现，待实机验收 |
| 交互与监听 | KO-I3 | 接入 macOS `CGEventTap(ListenOnly)` 全局只读监听、密码保护与 TCC 引导 | 高（需授权确认） | 已实现，待实机验收 |
| 交互与监听 | KO-I4 | 完整按键符号映射（方向键/`⇥`/`⎋`/`⌦`/`⇪`/`F1~F12`）、`⌥` 键位解析与连按去噪 | 高 | 已实现，待实机验收 |
| 性能与工程 | KO-P1 | `KeyOrbit.tsx` 高频 `rAF` 渲染隔离与滤镜开销优化 | 中 | 已实现，待实机验收 |
| 性能与工程 | KO-P2 | 补齐 CI 前端测试与窗口边界/防抖/键码单元测试 | 中 | 已完成 |

---

## 2. 已确认的关键设计决策

### 2.1 窗口显隐开销权衡与空闲防抖（`KO-W1`）

- **结论**：不采用“每次空闲立刻 `orderOut`”，也不采用“一旦打开就永不隐藏”，而是使用 **3～5 秒空闲防抖 `orderOut`**：
  - 在 macOS AppKit 中，对已创建的 `NSPanel` 调用 `orderOut(None)` / `orderFrontRegardless()` 只是摘除/挂回 WindowServer 合成层，**不会销毁或重建 `WKWebView`**，单次切换开销极低（亚毫秒级）。
  - 但如果彻底不隐藏，一块 `NSStatusWindowLevel + 1` 的透明 `NSPanel` 会长期留在最顶层合成树中，带来持续的层合成占位与全屏空间同步包袱。
  - **防抖策略**：所有字形和光雾动画播完回到 `frame === null` 后，启动一个 `3~5s` 计时器；若期间没有新按键则通知后端 `orderOut(None)`；若在倒计时内继续打字，直接取消计时器并无缝复用当前可见窗口，兼顾零重复切换抖动与静置零合成开销。

### 2.2 贴边“自然裁切而非整轨清空、且多屏不漏出”（`KO-W2`）

- **现状问题**：
  1. `dock_window.rs` 的 `key_orbit_anchor` 仅按 `screen.visibleFrame()` 精确查找球心；悬浮球靠近顶部菜单栏或系统程序坞边缘时，球心落出 `visibleFrame()` 会直接返回 `None` 触发 `clear_overlay`，导致整条轨道突然完全消失。
  2. `key_orbit_window.rs` 的 `layout_orbit` 在贴边时先强行压缩 `radius_x`/`radius_y` 至最小 `22.0 pt`（小于 36 pt 阴阳球半径，导致文字直接压在球面上），再紧缩失败才整轨清空。
- **新方案**：
  - **屏幕锚点逐级回退**：`key_orbit_anchor` 按 `contains(visibleFrame)` → `intersects(visibleFrame)` → `contains(screen.frame())` 查找所在显示器，同时记录物理完整屏幕范围 `screen.frame()` 与安全可用范围 `visibleFrame`。
  - **保住轨道最小半径**：`radius_x` / `radius_y` 不再压进球体内部（始终保持大于球体安全净空半径，如 `radius_x >= 52.0`、`radius_y >= 46.0`），确保轨道和文字不会塌缩压球。
  - **单屏边缘自然裁切**：按完整轨道计算期望矩形后，**仅将窗口 `frame` 裁剪（intersect）在当前所在显示器的 `screen.frame()` 内**，同步把窗口内的相对球心 `(center_x, center_y)` 换算为裁剪后的局部坐标传递给前端；超出屏幕一侧的自然被窗口边界干净裁掉，屏幕可见区内的轨道和字形正常显示，且绝不会跨界漏到双屏的另一块屏幕上。

### 2.3 键盘输入时自动收起悬浮球圆环（`KO-I2`）

- **设计依据**：用户展开悬浮球圆环（`DockView::Ring`）的典型意图是用鼠标点击启动/切换应用；一旦开始键盘输入，圆环已不再需要，且展开态的大圆环与外圈应用图标会遮挡环绕按键视觉。
- **触发条件与保护边界**：
  - **触发条件**：当前处于 `DockView::Ring`（纯圆环展开态），且没有打开设置面板、没有打开文件选择框、没有正在进行圆环拖拽排序，收到真实键盘输入（或开启后的有效按键事件）时，立即自动收起圆环回到 `DockView::Ball`，随后由按键环绕浮层紧贴收起态阴阳球开始绘制。
  - **严格保护**：处于 `DockView::BallSettings` / `DockView::RingSettings` / `DockView::Settings`（用户在「图标设置」「效率工具」搜索框或编辑器中打字）时，**绝不触发收起**。
  - **横条程序坞模式**：若用户当前模式为横条程序坞（`DockView::Dock`），不擅自强行切换显示模式；若未来不单独做横条按键条，则在面板上清晰标明按键环绕仅在悬浮球模式下生效。

### 2.4 特殊字符与修饰键分级视觉规范（`KO-V2`）

现状 `.is-modifier` 字号为 `16px`，反而比普通字符的 `20px` 更小；同时修饰键外圈 `::before` 只有 `16×16px / 0.75px` 边框，容易贴死符号尖角且在后弧缩放时发生亚像素闪烁。改用三级区分：

| 字符类别 | 覆盖键位示例 | 目标字号 | 色彩与高光策略 | 外廓细节 |
| --- | --- | --- | --- | --- |
| **普通键** | 字母、数字、常用标点 | `19~20px` | 保留前弧香槟金 / 后弧冷银渐层 | 补一层极淡暗墨弥散底衬 |
| **动作 / 功能键** | `⏎` `⌫` `␣` `⇥` `⎋` `⌦` `⇪` `↑↓←→` `F1~F12` | `21~22px`（单字符略大、多字符微收宽距） | 暖金亮白高光，提高与普通字符的辨识对比 | 加微弱内聚冷暖光晕 |
| **修饰键** | `⌘` `⇧` `⌥` `⌃` | `22~23px` | 保持淡蓝紫高光字面，字重更饱满 | 外圈 `::before` 扩至 `26~28px`、线宽 `1px`（靠透明度控轻重，避免 `<1px` 断线） |

### 2.5 真实键盘监听的最小权限与安全红线（`KO-I3`）

- **权限范围**：仅使用只读监听 `CGEventTapCreate(..., kCGEventTapOptionListenOnly, ...)`，仅依赖 macOS **「输入监控（Input Monitoring / `kTCCServiceListenEvent`）」**，绝不申请「辅助功能（Accessibility）」或「屏幕录制」，绝不拦截、修改或注入按键。
- **默认关闭 + 惰性启停**：功能默认关闭；未打开开关时不创建 `CGEventTap`、不触发系统授权弹窗、零后台轮询；关闭开关立即停止 RunLoop 并销毁监听线程。
- **隐私与内存约束**：
  - 每次事件回调强制检查 `IsSecureEventInputEnabled()`，在密码输入框、钥匙串授权或终端 `sudo` 等安全输入场景下**完全静默**（不上报任何字符，也不更新连击或光雾，避免暴露密码长度与输入节奏）。
  - 所有按键数据仅在内存中瞬时流转供实时绘制，**绝不写入磁盘、日志或剪贴板，绝不联网**。
- **ad-hoc 签名兼容提示**：鉴于当前发布包采用本地 ad-hoc 签名（`signingIdentity: "-"`），版本更新重编后二进制 CDHash 变化会导致旧「输入监控」授权静默失效；后端通过 `CGPreflightListenEventAccess()` 及实际创建 tap 结果精准识别状态，并在面板提供明确提示与一键跳转「系统设置 → 隐私与安全性 → 输入监控」按钮。

---

## 3. 各分项详细说明与预计修改文件

### 3.1 窗口与边界（`KO-W1` ～ `KO-W4`）

- **`KO-W1` 空闲防抖隐藏原生窗口**
  - **涉及文件**：`src/KeyOrbit.tsx`、`src-tauri/src/key_orbit_window.rs`、`src-tauri/src/lib.rs`
  - **改动说明**：新增受控命令 `hide_key_orbit_if_idle`（仅允许 `key-orbit` 窗口调用，校验当前确实无挂起事件后调用 `orderOut(None)`）。前端在 `paint` 回到 `setFrame(null)` 后启动 `3500ms` 定时器触发隐藏，新按键到达时立即 `clearTimeout`。
- **`KO-W2` 贴边自然裁切与屏幕定位修复**
  - **涉及文件**：`src-tauri/src/dock_window.rs`、`src-tauri/src/key_orbit_window.rs`
  - **改动说明**：修复 `key_orbit_anchor` 仅查 `visibleFrame()` 的问题，补充到 `screen.frame()` 的回退并返回完整屏幕矩形；重写 `layout_orbit`，保持轨道最小安全半径（不侵入球体与专注环），将轨道期望外接矩形与 `screen.frame()` 求交裁剪，重新计算窗口内相对 `center_x`/`center_y` 与可见槽位。
- **`KO-W3` 窗口边距、全屏同步与面板避让**
  - **涉及文件**：`src-tauri/src/key_orbit_window.rs`、`src-tauri/src/dock_window.rs`
  - **改动说明**：`PADDING` 由 `15.0` 提升至 `24.0 pt`（避免前弧放大、阴影和退场模糊贴边裁切）；`create_overlay` 补齐 `setFloatingPanel(true)` 与 `NSWindowCollectionBehavior::Stationary`；在 `set_fullscreen_overlay` 切换 `Accessory ↔ Regular` 时同步刷新 `key-orbit` 的 `NonactivatingPanel` 掩码、浮动状态与窗口层级；当 `DockView::BallSettings` 打开且与输入监听冲突时妥善管理叠放/暂隐规则。
- **`KO-W4` 光雾透明度数学修复**
  - **涉及文件**：`src/KeyOrbit.tsx`
  - **改动说明**：将 `mistOpacity` 计算限制在 `[0, 1]` 区间避免首帧因 `rAF` 时钟偏差出现负值；光雾尚未完全淡出时若有新输入到达，根据当前实时透明度反推等效 `mistStartedAt`，实现无缝续接淡入而非瞬跳回 `1.0`。

### 3.2 样式与视觉（`KO-V1` ～ `KO-V4`）

- **`KO-V1` 后弧字形 3D 球体遮挡 + 专注钟进度环联动**
  - **涉及文件**：`src/KeyOrbit.tsx`、`src/key-orbit.css`、`src/key-orbit-layout.ts`、`src-tauri/src/key_orbit_window.rs`、`src/Dock.tsx`
  - **改动说明**：按 `point.depth < 0` 与 `point.depth >= 0` 将字形分为后弧层与前弧层；后弧字形层施加与 `.key-orbit-mist-layer.is-rear` 同款的圆形球体 `mask-image`；`RADIUS_Y` 从 `46.0` 适度提高至 `50.0~52.0 pt`；当专注钟处于非空闲状态时，通知浮层或同步状态将遮罩净空半径外扩至覆盖专注进度环（`~49 pt`），彻底避免后弧文字穿插压在球体或流金进度弧上。
- **`KO-V2` 特殊字符与修饰键分级放大**
  - **涉及文件**：`src/KeyOrbit.tsx`、`src/key-orbit.css`
  - **改动说明**：为字形区分 `normal` / `action` / `modifier` 三类样式；修饰键 `22~23px`、动作键 `21~22px`、普通键 `19~20px`；`.key-orbit-glyph.is-modifier::before` 外环扩至 `26~28px`、`border-width: 1px`，并调整 `transform` 与内边距使符号居于光环正中。
- **`KO-V3` 浅色背景可读性加固 & 动画抛光**
  - **涉及文件**：`src/KeyOrbit.tsx`、`src/key-orbit.css`
  - **改动说明**：在浅色壁纸/白底浏览器下为字形叠加温和暗烟墨弥散底衬（多层克制阴影，保持通透而不脏）；`OrbitLights` 切片由 `glyphs.slice(0, 2)` 放宽到 `slice(0, 4)`；`.key-orbit-glyph-ink` 增加 `padding: 1px 2px` 避免渐变文字剪裁边缘缺角。
- **`KO-V4` 进阶微交互（按需）**
  - **涉及文件**：`src/KeyOrbit.tsx`、`src/key-orbit.css`、`src-tauri/src/key_orbit_input.rs`（规划中）
  - **改动说明**：① 真实监听按住修饰键未松手时，在轨道起点附近点亮极微弱的蓝紫呼吸星点；② 连按同一组合快捷键时优化相邻键推进节奏与微光弧；③ 新建入场点微尘光效。

### 3.3 交互与真实键盘监听（`KO-I1` ～ `KO-I4`）

- **`KO-I1` 移除临时输入预览并全局化开关**
  - **涉及文件**：`src/components/KeyOrbitPreview.tsx`（重构/替换）、`src/DeveloperTools.tsx`、`src/DockSettings.tsx`、`src/Dock.tsx`、`src-tauri/src/dock_window.rs`、`src-tauri/src/key_orbit_window.rs`
  - **改动说明**：移除只读 `<input>` 临时预览方案；在 Rust `KeyOrbitState` 维护会话开关并持久化或提供状态同步；在右键统一菜单加入「开启/关闭按键环绕」快捷项，在「效率工具」保留清晰的控制卡片（含权限状态、模式说明、快捷键过滤选项），关闭设置面板后继续保持开启。
- **`KO-I2` 键盘输入自动收起展开圆环**
  - **涉及文件**：`src-tauri/src/key_orbit_window.rs`、`src-tauri/src/dock_window.rs`、`src/Dock.tsx`
  - **改动说明**：在收到有效键盘事件且确认当前为 `DockView::Ring`（非设置态、非排序态）时，向 `dock` 窗口下发安全收起事件或同步视图切换回 `DockView::Ball`，并立即在收起后的小球上呈现按键环绕。
- **`KO-I3` macOS `CGEventTap(ListenOnly)` 全局只读监听**
  - **涉及文件**：新增 `src-tauri/src/key_orbit_input.rs`，更新 `src-tauri/Cargo.toml`、`src-tauri/src/lib.rs`、`src-tauri/src/key_orbit_window.rs`、`src-tauri/Info.plist`
  - **改动说明**：封装独立、受控的 CoreGraphics EventTap 线程（监听 `KeyDown` 与 `FlagsChanged`），使用 `kCGEventTapOptionListenOnly`；检查 `CGPreflightListenEventAccess` / `CGRequestListenEventAccess` 与 `IsSecureEventInputEnabled()`；处理 `kCGEventTapDisabledByTimeout`；实现状态检查命令与一键跳转系统设置的受控指令（仅打开 `x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent`）。
- **`KO-I4` 完整按键符号映射与去噪**
  - **涉及文件**：`src-tauri/src/key_orbit_input.rs`、`src-tauri/src/key_orbit_window.rs`、`src/KeyOrbit.tsx`、`src/key-orbit-layout.ts`
  - **改动说明**：使用 macOS virtual keycode + 当前键盘布局翻译（如 `UCKeyTranslate` 或 `TISCopyCurrentKeyboardInputSource` 方案）解析基础按键，避免 `⌥ + 字母` 输出 `å`/`ç` 等生僻字符；扩展支持 `↑ ↓ ← →`、`⇥`、`⎋`、`⌦`、`⇪`、`F1~F12`；处理长按 `autorepeat` 限流与修饰键独立按下/组合判定。

### 3.4 性能与工程（`KO-P1` ～ `KO-P2`）

- **`KO-P1` 高频 `rAF` 渲染性能优化**
  - **涉及文件**：`src/KeyOrbit.tsx`、`src/key-orbit.css`
  - **改动说明**：使用 `React.memo` 隔离 `<OrbitMist>`（内部包含 `feGaussianBlur` SVG 滤镜）与 `<OrbitLights>`，避免 60～120Hz 帧更新时反复重绘不变的滤镜定义；非退场阶段不挂载 `blur(0px)` filter；精简多余的多重 `drop-shadow`。
- **`KO-P2` CI 与测试补齐**
  - **涉及文件**：`.github/workflows/release.yml`、`src/key-orbit-layout.test.ts`、`src-tauri/src/key_orbit_window.rs`
  - **改动说明**：将 `node --experimental-strip-types src/key-orbit-layout.test.ts` 接入 `release.yml` 的 `Run frontend unit tests`；在 Rust 和前端分别补齐贴边裁剪计算、多屏不越界、空闲隐藏状态机与键码映射单测。

---

## 4. 建议执行轮次

遵守 `AGENTS.md` 单轮执行规则，每次开发只推进一轮，每轮完成后运行对应自动化检查并汇报：

| 轮次 | 包含任务 | 核心交付 | 前置条件 |
| --- | --- | --- | --- |
| **第 1 轮** | `KO-W1`～`KO-W4`、`KO-P2` | 空闲防抖隐藏、贴边自然裁切与多屏不越界、`PADDING` 与全屏属性补齐、光雾钳制与 CI 测试接入 | 用户确认启动本优化方案 |
| **第 2 轮** | `KO-V1`～`KO-V3`、`KO-P1` | 后弧 3D 球体遮挡与专注钟联动、特殊字符/修饰键分级放大、浅色背景底衬与 `rAF` 性能优化 | 第 1 轮检查通过 |
| **第 3 轮** | `KO-I1`、`KO-I2` | 去掉临时 `<input>` 预览、开关状态全局化 + 右键菜单接入、键盘输入自动收起展开圆环逻辑框架 | 第 2 轮检查通过 |
| **第 4 轮** | `KO-I3`、`KO-I4` | `CGEventTap(ListenOnly)` 全局只读监听、`IsSecureEventInputEnabled` 隐私静默、权限状态引导、完整键码翻译与去噪 | **需用户再次明确批准引入 macOS「输入监控」权限** |
| **第 5 轮** | `KO-V4` + 打包验收 | 进阶微交互打磨（按需）、安全扫描、本地测试包构建与第 5 节完整实机验收 | 第 4 轮检查通过 |

### 第 1 轮验证记录（2026-12-02）

- 已完成 `KO-W1`、`KO-W2`、`KO-W3`、`KO-W4` 与 `KO-P2`（第 1 轮部分）：
  - `src-tauri/src/dock_window.rs`：`key_orbit_anchor` 改为 `visibleFrame` → `frame` 逐级回退定位并返回物理屏幕范围与全屏覆盖标记；`set_fullscreen_overlay` 切换时同步刷新 `key-orbit` 浮层面板状态。
  - `src-tauri/src/key_orbit_window.rs` & `lib.rs`：`PADDING` 扩至 `24.0 pt`；补齐 `setFloatingPanel` 与 `Stationary` 集合行为；`layout_orbit` 保持完整轨道半径并裁剪至当前显示器内；`GlyphEvent` 增加递增 `seq` 并在受控命令 `hide_key_orbit_if_idle` 中校验序列号与 `pending` 队列后再 `orderOut(None)`。
  - `src/key-orbit-layout.ts` & `src/KeyOrbit.tsx`：新增 `computeMistOpacity`（`[0, 1]` 钳制）与 `resumeMistStart`（淡出中途恢复打字平滑续接）；动画清空后延迟 `3500ms` 防抖触发空闲隐藏。
  - `.github/workflows/release.yml`：补齐 `node --experimental-strip-types src/key-orbit-layout.test.ts`。
- 自动化检查结果：
  - `pnpm exec tsc --noEmit`：通过。
  - `pnpm build`：通过（58 modules，`vite build` 185ms）。
  - 前端 5 组单元测试（`dock-layout.test.ts`、`key-orbit-layout.test.ts`、`focusTimer.test.ts`、`devTools.test.ts`、`updaterState.test.ts`）：全部通过。
  - `cd src-tauri && cargo test --offline --locked --lib`：通过（70 passed, 0 failed；含 `select_orbit_screen_falls_back_near_dock_and_keeps_active_display`、`edge_layout_clips_to_current_display_while_preserving_orbit_and_ball_anchor`、`overlay_style_mask_toggles_nonactivating_panel`、`idle_hide_respects_sequence_and_pending_queue`）。
  - `cd src-tauri && cargo clippy --offline --locked --lib`：通过（仅保留既有 6 项历史警告，0 新增警告）。
- 本地测试包构建（含太极悬浮球「温润玉金」柔光与第 1 轮优化）：
  - `CARGO_NET_OFFLINE=true pnpm build:local`：构建成功，生成 Apple Silicon ad-hoc 签名包 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.24 MiB` / `du -sh` 显示 `11M`）。
  - `codesign --verify --deep --strict --verbose=2`：通过（`valid on disk`、`satisfies its Designated Requirement`）。
  - `plutil -lint` 与 `plutil -p`：通过，仅声明既有 `NSAppBundlesUsageDescription`，未新增辅助功能、输入监控、屏幕录制或自动化权限说明。
- 需用户实机确认：贴边自然裁切、贴近 Dock/菜单栏不整体消失、双屏不漏出、全屏空间可见开关切换、停输 3.5 秒后空闲隐藏、光雾淡出中途打字不跳变，以及太极悬浮球温润玉金柔光观感。

### 实机全局监听与开关改造记录（2026-12-02）

- 已按用户指令提前合并并完成 `KO-I1`、`KO-I2`、`KO-I3`、`KO-I4` 与 `KO-P2`（键码与菜单单测）：
  - **字号与防重叠微调**：恢复紧凑轨道 `76 × 46 pt`（`PADDING = 30.0 pt`），普通字符最小 `24px`、特殊字符（`⌘ ⇧ ⌥ ⌃ ⇪ ␣ ⏎ ⌫ ⇥ ⎋ ⌦ ← → ↑ ↓`）最小 `32px`，修饰键细弧光环 `36 × 36px`；改用按字形实际宽度动态分配弧距，消除相邻 `⇧ ⌘` 重叠。
  - **移除临时预览并新增全局「显示按键」开关**：删除 `src/components/KeyOrbitPreview.tsx` 与后端 `push_key_orbit_glyph` 命令；在「通用设置」与阴阳球右键快捷菜单增加「显示按键」开关及「打开输入监控设置」按钮；关闭设置面板后按键显示继续生效。
  - **macOS `CGEventTap(ListenOnly)` 只读监听与隐私安全**：新增 `src-tauri/src/key_orbit_input.rs`，仅调用 `CGPreflightListenEventAccess` / `CGRequestListenEventAccess` / `CGEventTapCreate(..., kCGEventTapOptionListenOnly, ...)` 申请「输入监控」权限（不申请辅助功能），在主线程 RunLoop 运行，遇 `IsSecureEventInputEnabled() != 0` 自动静默密码输入，忽略长按重复并正确解析 `⌥` / `⌘` / `⌃` 组合基础键与方向/编辑/修饰键。
  - **圆环自动收起**：仅在 `DockView::Ring` 且无弹窗/无排序时收到真实按键自动收起圆环并显示按键；打开设置面板打字绝不误收。
- 自动化检查结果：
  - `pnpm exec tsc --noEmit` & `pnpm build`（57 modules，166ms）：通过。
  - 前端 5 组单元测试（含 `key-orbit-layout.test.ts` 双修饰键 `>= 42pt` 防重叠测试）：全部通过。
  - `cd src-tauri && cargo test --offline --locked --lib`：通过（72 passed, 0 failed；含 `key_orbit_input::tests`、`key_orbit_window::tests`、`dock_window::tests`）。
  - `cd src-tauri && cargo clippy --offline --locked --lib`：通过（0 新增警告，仅保留既有 6 项历史警告）。
- 本地测试包构建与核查：
  - `CARGO_NET_OFFLINE=true pnpm build:local`：成功生成 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.26 MiB` / `du -sh` 为 `11M`）。
  - `codesign --verify --deep --strict --verbose=2`、`plutil -lint`、`plutil -p` 均通过，`Info.plist` 仅含 `NSAppBundlesUsageDescription`。
- 待实机验收：首次开启「显示按键」引导授权「输入监控」、跨应用按键/快捷键显示、圆环打字自动收起、密码框静默保护与修饰键弧线视觉确认。

### 第 2 轮视觉与性能升级记录（2026-12-02）

- 已完成 `KO-V1`、`KO-V2`（完整细光环精修）、`KO-V3` 与 `KO-P1`：
  - **完整光环 + 双段流光**：`key-orbit.css` 将修饰键两段斜弧改为完整 `36 × 36px` 淡蓝紫细光环并加一次 `320ms` 入场环面扫光；字面在入场前 `300ms` 播放斜向金属扫光；`key-orbit-layout.ts` 新增 `orbitArcSegmentPath` 与 `glyphMotionTrail`，在字符沿轨道推进与退场滑行期间绘制无滤镜渐变短尾流光，静止零绘制。
  - **3D 后弧遮挡与专注钟外环联动**：`key_orbit_window.rs`（`set_key_orbit_focus_ring`）与 `Dock.tsx` 实时同步专注钟活跃状态；`KeyOrbit.tsx` 将光雾、流光尾迹与字形严格按前后弧分层（`depth < 0.5` 为后弧），后弧三层共套用圆形球体 `mask-image`，专注钟开启时遮罩半径扩至 `42px` 避开墨绿/暖金外环。
  - **浅色背景可读性与性能优化**：增强暗墨投影与后弧最低不透明度（`0.72`），光弧切片增至 4 条；`OrbitMistSvg` 与 `OrbitLights` 使用 `React.memo` 隔离不变 SVG 滤镜，非退场阶段移除 `blur(0px)` 滤镜，并遵守 `prefers-reduced-motion: reduce`。
- 自动化检查结果：
  - `pnpm exec tsc --noEmit` & `pnpm build`（57 modules，171ms）：通过。
  - 前端 5 组单元测试（含 `key-orbit-layout.test.ts` 新增流光静止零绘制与推进/滑行段落断言）：全部通过。
  - `cd src-tauri && cargo test --offline --locked --lib`：通过（72 passed, 0 failed）。
  - `cd src-tauri && cargo clippy --offline --locked --lib`：通过（0 新增警告，仅保留既有 6 项历史警告）。
  - `CARGO_NET_OFFLINE=true pnpm build:local`：成功生成 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.26 MiB`），`codesign --verify --deep --strict --verbose=2` 与 `plutil -lint` 通过。
- 待实机验收：完整光环与入场扫光、字面扫光与沿轨尾迹流光、后弧 3D 遮挡与专注钟联动、浅色背景清晰度。

### Shift 智能显示优化记录（2026-12-02，选项 A）

- 按用户选定「选项 A」重构 `src-tauri/src/key_orbit_input.rs` 中的修饰键状态机（`ModifierTapState`）：
  - **`Shift + 字母 / 数字 / 标点 / 空格`**：隐藏 `⇧`，仅显示最终大写字母、上档符号或空格（如 `A`、`@`、`#`、`␣`）。
  - **`Shift + 快捷键修饰键`**：保留 `⇧` 并按真实按下先后顺次显示（如 `Shift → Cmd → a` 显示 `⇧ ⌘ A`，`Cmd → Shift → a` 显示 `⌘ ⇧ A`，`⌥` / `⌃` 同理）。
  - **`Shift + 导航/编辑特殊键`**：保留 `⇧`（覆盖 `⏎` `⇥` `⌫` `⌦` `⎋` `←` `→` `↑` `↓`；连续按住 `Shift` 多次按方向键仅在首键前补发一次 `⇧`）。
  - **单独轻点并松开 `Shift`（如切换中英文输入法）**：在松开时补发一次 `⇧`。
  - **边界保护**：遇到 `IsSecureEventInputEnabled() != 0`、事件监听超时重挂、长按 `autorepeat` 或无映射按键（如 `F1`）以及 `Shift + CapsLock` 时立即清空 `pending_shift`，绝不延迟误发 `⇧`。
- 自动化检查与重新打包：
  - `cd src-tauri && cargo test --offline --locked --lib`：通过（77 passed, 0 failed，含新增 `ModifierTapState` 完整组合与边界单测）。
  - `cd src-tauri && cargo clippy --offline --locked --lib`：通过（0 新增警告，仅保留既有 6 项历史警告）。
  - `CARGO_NET_OFFLINE=true pnpm build:local`：成功重建 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.26 MiB`），`codesign --verify --deep --strict --verbose=2` 与 `plutil -lint` 通过。
- 待实机验收：`Shift` 输入大写字母/符号/空格、单点 `Shift`、`⇧⌘A` / `⌘⇧A`、`⇧⇥` / `⇧←`。

### 按键配色预设与输入监控权限体验升级记录（2026-12-02）

- **5 套按键配色预设与本地持久化**：
  - `src-tauri/src/model.rs`、`storage.rs`、`key_orbit_window.rs`、`lib.rs`：新增 `KeyOrbitTheme`（`gold` 流金星银、`jade` 青玉琉璃、`frost` 霜雪星冰、`crimson` 绯霞鎏金、`aurora` 星渊极光），持久化至 `config.json`，支持启动恢复与 `set_key_orbit_theme` 实时切换。
  - `src/key-orbit-themes.ts`、`KeyOrbit.tsx`、`key-orbit.css`、`key-orbit-layout.ts`：字面三段渐变、修饰键对比色、光环/扫光、轨道光雾、脉冲光弧与运动流光全套协同调色；在 `DockSettings.tsx` 与 `dock.css` 新增 5 张带实时字环预览的配色卡片。
- **输入监控权限检测与引导升级**：
  - `src/Dock.tsx`、`DockSettings.tsx`：切回应用窗口（`focus` / `visibilitychange`）及打开「通用设置」自动刷新权限状态；右键开启失败的报错改在「显示按键」面板内展示而非落到太极球 `!` 徽标；未授权时新增「重新检测」「重启应用」（基于 `plugin-process` `relaunch()`）及三步“删旧重加重启”排查说明。
  - `scripts/build-local.mjs`、`package.json`、`.github/workflows/release.yml`：`build:local` 支持可选 `APPLE_SIGNING_IDENTITY`（默认仍为 `-`），并在 Release 更新说明补充免费版跨版本升级重加「输入监控」指引。
- 自动化检查与重新打包：
  - `pnpm exec tsc --noEmit` & `pnpm build`（58 modules，163ms）：通过。
  - 前端 5 组单元测试（含 `key-orbit-layout.test.ts` 新增 5 套主题校验断言）：全部通过。
  - `cd src-tauri && cargo test --offline --locked --lib`：通过（78 passed, 0 failed，含 `key_orbit_theme_persists_with_existing_data_and_rejects_unknown_value_without_overwriting`）。
  - `cd src-tauri && cargo clippy --offline --locked --lib`：通过（0 新增警告，仅保留既有 6 项历史警告）。
  - `CARGO_NET_OFFLINE=true pnpm build:local`：成功重建 `src-tauri/target/release/bundle/macos/Icon Manager.app`（`11.28 MiB`），`codesign --verify --deep --strict --verbose=2` 与 `plutil -lint` 通过。
- 待实机验收：5 套配色实时切换与深浅背景观感、从系统设置返回自动刷新权限状态、点击「重启应用」以及「`-` 移除 → `+` 重加 → 重启」恢复权限流程。

---

## 5. 实机验收清单

全部轮次完成并打包后，需在真实 macOS 上逐项确认：

1. **贴边与多屏边界**：将悬浮球拖到屏幕左/右/下/上缘（含菜单栏与系统程序坞附近）及双屏交界处按键，确认轨道不压进阴阳球、超屏部分自然裁切、屏幕内清晰可见且不漏到另一块屏幕。
2. **原生全屏空间**：在全屏 IDE / 终端 / 浏览器中按快捷键，确认按键环绕正常叠加在全屏应用上方，且不夺取当前应用键盘焦点。
3. **3D 遮挡与专注钟联动**：连续输入 16 个字符观察后弧，确认字形与光雾自然隐没在球体背后不穿帮；开启专注钟计时后，后弧字形不压在墨绿/暖金进度环上。
4. **特殊字符与深浅背景观感**：对比字母、`⌘⇧⌥⌃` 与 `⏎⌫␣⇥⎋↑↓←→`，确认特殊键略大醒目、外圈细光环均匀不闪烁；分别在深色终端与纯白网页上观察，确认均清晰可辨。
5. **展开圆环自动收起与设置保护**：鼠标点开圆环后直接键盘输入，确认圆环顺滑收起并围绕小球展示按键；打开「设置 → 效率工具 / 图标设置」并在输入框打字时，确认设置面板绝不误收起。
6. **空闲隐藏**：停止输入等待 3～5 秒，确认窗口自动隐藏释放合成层；连续打字间隙不发生闪烁重开。
7. **真实监听、隐私与权限引导**：
   - 未开启功能时零弹窗、零监控；
   - 授权「输入监控」后可在任意普通应用（Xcode / VS Code / 终端 / 浏览器）正常展示按键与 `⌥` 组合键；
   - 焦点切入系统密码框、浏览器密码框或终端 `sudo` 时完全静默不显示任何按键或节奏；
   - 拒绝或撤回权限（及重新打包签名变化）后，面板有明确状态说明与一键跳转系统设置入口。
