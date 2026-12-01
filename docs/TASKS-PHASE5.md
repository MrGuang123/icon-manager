# 第五阶段任务：v1.0 公开发布准备、图标瘦身与免费热升级

> 状态：2026-12-01 第 1～5 轮全部实现、全量核查与 v1.0.0 打包已完成，待用户在真实 macOS 上做 `P5-05` 最终实机验收并推送 Tag 发版  
> 需求：`docs/PRD-PHASE5.md` v1.0  
> 规则：沿用 `AGENTS.md` 与 `docs/TASKS.md` 的单轮执行、真实验证和安全约束

待用户明确启动第五阶段后，按下列轮次推进。每次开发只执行一轮，完成该轮的实现和适用检查后停止。涉及 `.dmg` 实机挂载安装、Gatekeeper 行为与真实 GitHub Releases 端到端热升级的验证，必须由用户在真实 macOS 上最终确认，AI 不得代签通过。

| 轮次 | 任务 | 交付 | 状态 |
| --- | --- | --- | --- |
| 第 1 轮 | P5-01 | 按已定稿方案 B 批量压缩 74 张内置 PNG 图标并验证 `builtin.rs` 单测 | `[x] 已完成（2026-11-30）` |
| 第 2 轮 | P5-02 | v1.0 发版元数据定稿、`LICENSE`、`.dmg` 打包脚本与本地 `.dmg` 试打 | `[x] 已完成（2026-11-30）` |
| 第 3 轮 | P5-03 | `tauri-plugin-updater` + 受控发布页跳转、真实仓库 `MrGuang123/icon-manager` 接入、「通用设置」检查更新与双保险热升级 UI | 实现完成（端到端拉取安装待 `P5-05` 实机验收） |
| 第 4 轮 | P5-04 | `.github/workflows/release.yml` 自动发版工作流与用户安装升级 `README.md` | `[x] 已完成（2026-12-01）` |
| 第 5 轮 | P5-05 | 填入 Tauri 公钥后执行全量核查、`v1.0.0` 打包与端到端实机验收 | 已完成公钥接入、全量核查与 `v1.0.0` `.dmg`/`.app` 打包，**待用户实机最终验收** |

阶段门禁：

- 第 1～5 轮按顺序推进。`P5-05` 完成且用户明确确认之前，不得宣布第五阶段完成。
- Phase 2 `Gate 2`（`未通过`）、Phase 3（2026-11-27 已验收）与 Phase 4（2026-11-30 已验收）状态各自独立保留，不得篡改。
- 未获用户提供真实 GitHub 仓库地址与 Ed25519 公钥前，第 3～4 轮统一使用 `<GITHUB_OWNER>/<GITHUB_REPO>` 与 `<TAURI_UPDATER_PUBKEY>` 占位符完成结构开发与检查；在真实地址未替换前，`tauri build` 如无法校验占位 endpoint，需先做配置校验与明确说明。

---

## P5-01：内置图标批量压缩与打包瘦身（第 1 轮）

**状态：** [x] 已完成（2026-11-30）

**目标：** 按已定稿的**方案 B（`512×512` + 256 色高精度量化，`FASTOCTREE` + `FLOYDSTEINBERG`）**压缩 `src-tauri/resources/builtin-icons/` 下全部 74 张 PNG，将资源体积从 `75.56 MiB` 降至约 `3.62 MiB` 并保持透明通道与图标映射完整。

前置确认：

- [x] 用户已审阅 `icon_compression_preview` 对比结果并授权选定方案：**方案 B（512×512 256 色高精度量化）**。

任务：

- [x] 使用非破坏备份（会话 Scratch 目录 `builtin-icons-originals-backup.tar`）与原子替换脚本对 `src-tauri/resources/builtin-icons/` 下 74 张 PNG 执行方案 B 压缩，保持全部子目录、文件名和总数量 `74` 不变（75.56 MiB → 3.62 MiB，目录占用 3.8M，节省 95.2%，单张 30.0～74.9 KiB）。
- [x] 使用 macOS `sips` 核查全部 74 张图标：`pixelWidth: 512`、`pixelHeight: 512`、`hasAlpha: yes` 全部通过，并抽检实图视觉完整。
- [x] 运行 `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib` 与 `cargo clippy --manifest-path src-tauri/Cargo.toml --offline --lib` 确认内置图标索引与全部单测通过（因源图体积压缩至 42.6 KiB 低于 256px RGBA 缩略图 109.5 KiB，已同步移除 `src-tauri/src/thumbnail.rs` 单元测试中过时的 `thumb.len() * 5 < bytes.len()` 相对比例断言，生产代码未改动）。

验收：

- [x] 74 张 PNG 文件名与数量完全一致，体积显著缩减（75.56 MiB → 3.62 MiB），`cargo test --offline --lib`（61 passed, 0 failed）与 `cargo clippy --offline --lib`（0 新增警告）通过。

依赖：Phase 4（已验收）、用户选定压缩方案。

### 第一轮验证记录（2026-11-30）

- 压缩前备份：`/Users/ytg/.gemini/antigravity/brain/a3d6a7e8-dae4-402a-a604-258b8bed7429/scratch/builtin-icons-originals-backup.tar`（76M）。
- `sips` 全量核查（74 张）：74 × `pixelWidth: 512`、74 × `pixelHeight: 512`、74 × `hasAlpha: yes`。
- `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（61 passed, 0 failed，含 `builtin::tests::bundled_resources_match_every_registered_app_with_expected_pngs` 与 `thumbnail::tests::generates_real_256px_thumbnail_under_100kb_from_builtin_icon`）。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（0 新增警告，仅保留原有 6 项历史警告）。

---

## P5-02：v1.0 元数据整理与 `.dmg` 安装包配置（第 2 轮）

**状态：** [x] 已完成（2026-11-30）

**目标：** 完成首次公开发布所需的版本、Identifier、开源协议及 `.dmg` 构建配置整理。

前置确认：

- [x] Bundle Identifier 按标准 macOS 规范定稿为 **`com.iconmanager.desktop`**（作者邮箱展示在实施时同步处理）。

任务：

- [x] 统一版本号为 `1.0.0`（`package.json`、`src-tauri/Cargo.toml`、`src-tauri/Cargo.lock`、`src-tauri/tauri.conf.json`）。
- [x] 将 Bundle Identifier 从 `com.iconmanager.app` 同步更新为 `com.iconmanager.desktop`（`tauri.conf.json`、`src-tauri/src/catalog.rs::SELF_BUNDLE_ID`、`model.rs`、`builtin.rs` 与相关文档/单测），并增加一次性非破坏性配置迁移（旧开发目录 `com.iconmanager.app` → 新目录）。
- [x] 在根目录新增 MIT `LICENSE` 文件；`package.json` 与 `Cargo.toml` 的公开作者字段均使用 `ytg`。
- [x] 在 `package.json` 新增 `build:dmg` 本地打 `.dmg` 脚本（使用 `signingIdentity: "-"`），验证能在本机生成 `.dmg` 安装镜像且不新增敏感权限。

验收：

- [x] `pnpm exec tsc --noEmit`、`pnpm build`、`cargo test --offline --lib`、`cargo clippy --offline --lib` 与本地 `.dmg` 生成通过。

依赖：`P5-01`。

### 第二轮验证记录（2026-11-30）

- `pnpm exec tsc --noEmit`、`pnpm build`、`cargo test --offline --lib`（63 项）与 `cargo clippy --offline --lib` 通过。Clippy 报告 6 条既有警告。
- 迁移测试覆盖配置、片段、图标及缩略图保留，重复启动使用新版配置，同名冲突和符号链接拒绝，以及自身记录的标识更新。
- `bundle.createUpdaterArtifacts` 已开启。`build:local` 生成快速验收用 `.app`。`build:dmg` 根据签名私钥环境变量选择是否创建更新包，并以 Tauri 的 CI 模式跳过 Finder 排版自动化。脚本参数已用替身 CLI 校验，真实发布签名随 `P5-05` 验收。
- `pnpm build:dmg --ci` 离线构建通过，生成 `src-tauri/target/release/bundle/dmg/Icon Manager_1.0.0_aarch64.dmg`（Apple Silicon，8.60 MiB）。首次尝试时 pnpm 镜像不可达，依赖已从本机缓存恢复。沙箱内 `hdiutil` 返回「设备未配置」，获准在沙箱外重跑后成功。
- `hdiutil verify` 和只读挂载检查通过。镜像含 `Applications` 安装链接及 74 张内置 PNG。包内应用通过 `codesign --verify --deep --strict` 和 `plutil` 校验，签名为 ad hoc，标识为 `com.iconmanager.desktop`，版本为 `1.0.0`，entitlements 为空，用途说明仅有 `NSAppBundlesUsageDescription`。用户安装、真实旧数据迁移和 Gatekeeper 行为并入 `P5-05` 实机验收。

---

## P5-03：免费版检查更新与双保险热升级（第 3 轮）

**状态：** [ ] 实现完成，真实 GitHub Releases 端到端升级待 P5-05 实机验收

**目标：** 在严格保持“用户主动点击才请求指定 GitHub 地址、零后台轮询、不上传本地数据”的前提下，实现免费版应用内检查更新、一键下载安装热升级与手动下载 `.dmg` 双保险兜底。

任务：

- [x] 接入 `tauri-plugin-updater`（`2.14.1`）与 `tauri-plugin-process`（`2.4.0`），更新 `src-tauri/Cargo.toml`、`Cargo.lock`、`package.json`、`pnpm-lock.yaml`、`src-tauri/src/lib.rs`、`src-tauri/capabilities/dock.json`、`src-tauri/tauri.conf.json`；并顺手修复 `scripts/build-dmg.mjs` 对 `TAURI_SIGNING_PRIVATE_KEY_PATH`、`APPLE_SIGNING_IDENTITY` 与本地 CLI 路径的兼容性。
- [x] 在 `src-tauri/tauri.conf.json` 配置 `bundle.createUpdaterArtifacts: true` 与 `plugins.updater`（已填入真实仓库 `MrGuang123/icon-manager` 的 `latest.json` 地址，`pubkey` 暂用 `<TAURI_UPDATER_PUBKEY>` 占位待 `P5-05` 生成替换）。
- [x] 新增 `src-tauri/src/updater.rs` 与 `src/utils/releaseLinks.ts` 集中管理发布页常量（`https://github.com/MrGuang123/icon-manager/releases`），实现 `get_updater_info`（本地只读读取）与受控命令 `open_release_page`（仅允许打开写死且校验后的 HTTPS 发布页，调用 `NSWorkspace.openURL`，未引入通用 URL/Shell 打开权限）。
- [x] 新增 `src/utils/updaterState.ts`、`src/utils/updaterState.test.ts` 与 `src/hooks/useAppUpdater.ts`，并在 `src/DockSettings.tsx`「通用设置」底部与 `src/dock.css` 新增「版本与更新」交互区：
  - 显示当前版本（`v1.0.0`）与「检查更新」按钮（未点击绝不发任何网络请求）；
  - 展示最新版本、发布日期与更新说明，提供主按钮「下载并安装更新（含字节/百分比进度与「立即重启完成更新」触发）」及兜底按钮「前往 GitHub 下载 .dmg」；
  - 妥善处理未配置公钥、无网络、未发版 404、校验失败、只读镜像/权限受限或 App Translocation 等错误提示，引导降级手动下载。
- [x] 运行类型检查、构建、全部 4 组前端单测、`cargo test --offline --lib`（65 passed）与 `cargo clippy --offline --lib`（0 新增警告）。

验收：

- [x] 前后端编译、单元测试与 Clippy 通过；Capabilities 仅补充 `updater:default` 与 `process:allow-restart`，未引入后台静默请求或任意 URL 打开权限。
- [ ] 真实 GitHub Releases 拉取与安装流程留待 `P5-05` 端到端验证。

依赖：`P5-02`。

### 第三轮验证记录（2026-11-30）

- `pnpm exec tsc --noEmit && pnpm build`：通过（53 modules，`vite build` 209ms）。
- 前端单测：`src/dock-layout.test.ts`、`src/utils/focusTimer.test.ts`、`src/utils/devTools.test.ts`、`src/utils/updaterState.test.ts` 全部通过。
- `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（65 passed, 0 failed，含 `updater::tests::pubkey_configuration_detection_rejects_empty_and_placeholders` 与 `updater::tests::release_url_validation_allows_only_configured_github_releases`；注：在未更新本地全局 git index 环境下通过 `--config 'source.tuna.registry="sparse+https://mirrors.tuna.tsinghua.edu.cn/crates.io-index/"'` 使用已拉取的本地 sparse 缓存离线运行）。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（0 新增警告，仅保留原有 6 项历史警告）。
- 权限核查：`src-tauri/capabilities/dock.json` 仅包含 `core:event:allow-listen`、`core:event:allow-unlisten`、`dialog:allow-open`、`updater:default`、`process:allow-restart`。

---

## P5-04：GitHub Actions 自动发版与用户安装说明（第 4 轮）

**状态：** [x] 已完成（2026-12-01）

**目标：** 提供打 Tag 自动发布 `.dmg` + 更新包的工作流，并编写清晰面向终端用户的 `README.md`。

任务：

- [x] 新增 `.github/workflows/release.yml`：监听 `v*` tag（及 `workflow_dispatch`），在 `macos-latest` 自动执行全量前后端校验、构建 ad-hoc `.dmg` 与 Tauri updater 产物（`.app.tar.gz` / `.sig` / `latest.json`，支持未设私钥时安全降级仅构建 `.dmg`）并上传到 GitHub Releases；自动适配 `${{ github.repository }}`，规范使用 `uploadUpdaterJson`，并清晰标注 `TAURI_SIGNING_PRIVATE_KEY` Secret 与未来可选 Apple Developer ID 签名/公证环境变量位。
- [x] 更新根目录 `README.md`：面向 GitHub 用户全面升级为 v1.0 说明文档（覆盖第 1～5 阶段全部功能、`.dmg` 安装、免费 ad-hoc 无签名首次打开 `xattr -cr "/Applications/Icon Manager.app"` 指引、应用内升级与覆盖升级保留用户数据、零敏感权限与纯本地声明、真实仓库 `MrGuang123/icon-manager` 链接以及本地开发/测试/发版流程）。
- [x] 在本机离线校验 YAML 语法与所有仓库内链接一致性。

验收：

- [x] 工作流文件语法有效、不含有硬编码私钥、个人邮箱或私人绝对路径；`README.md` 中链接与目录树路径全部核实真实存在。

依赖：`P5-03`。

### 第四轮验证记录（2026-12-01）

- `PyYAML 6.0.3` 离线解析 `.github/workflows/release.yml` 通过：`YAML_STRUCTURE_OK`（`on.push.tags` / `on.workflow_dispatch` / `verify` / `publish` 依赖 / `tauri-apps/tauri-action@v0` + `uploadUpdaterJson` 正确）。
- 敏感信息与占位符扫描通过：`PRIVACY_AND_PLACEHOLDERS_OK`（无 `/Users/`、个人邮箱、`<GITHUB_OWNER>`/`<GITHUB_REPO>` 占位符及私钥内容）。
- `README.md` 内 18 处相对链接与目录树路径存在性校验全部通过：`README_LINKS_AND_PATHS_OK`。

---

## P5-05：替换公钥与密钥、全量核查与 v1.0 实机验收（第 5 轮）

**状态：** [ ] 已完成公钥配置、全量检查与 v1.0.0 打包核查，待用户实机最终验收

**目标：** 生成 Tauri Ed25519 公私钥并将公钥写入 `src-tauri/tauri.conf.json`（替换 `<TAURI_UPDATER_PUBKEY>`，私钥配置到 GitHub Secret `TAURI_SIGNING_PRIVATE_KEY`），执行全量检查、打包 `.dmg` 与端到端升级实机验收。

前置确认：

- [x] 真实 GitHub 仓库路径已确认为 `MrGuang123/icon-manager` 并落盘 `tauri.conf.json`、`updater.rs`、`releaseLinks.ts`、`README.md`。
- [x] 用户已在本机生成 Tauri Ed25519 密钥对并确认私钥仅保存于仓库外；已校验并填入纯净公钥（Key ID `92F6B9737CC57F76`），且在 `.gitignore` 追加 `*.key` / `*.key.pub` 防呆（待用户在 GitHub Secret 填入 `TAURI_SIGNING_PRIVATE_KEY`）。

任务：

- [x] 替换 `src-tauri/tauri.conf.json` 中的 `<TAURI_UPDATER_PUBKEY>` 占位符（`docs/PRD-PHASE5.md` 第 5 节其余仓库位置均已完成）。
- [x] 运行全量检查（`tsc --noEmit`、`vite build`、全部 4 组前端单测、`cargo test --offline --lib`、`cargo clippy --offline --lib`）。
- [x] 本地构建并签名检查 `Icon Manager_1.0.0_aarch64.dmg` 与 `Icon Manager.app`（`codesign --verify --deep --strict`、`plutil`、`icns` 与 74 PNG 一致性、源码与二进制安全扫描；保留 `Icon Manager P3-23.app` 与 `Icon Manager P4-07.app`）。
- [ ] 用户配置 GitHub Secret `TAURI_SIGNING_PRIVATE_KEY`、在真实 macOS 上完成 `docs/PRD-PHASE5.md` 第 6 节实机验收并明确确认通过。

验收：

- [x] 新 `.dmg`/`.app` 与全量检查通过（注：自定义源码零禁止字符串，二进制仅 `tauri-plugin-updater` 官方内部替换逻辑含 `osascript`/`OSAScript`）。
- [ ] 用户在真实 macOS 上完成 `.dmg` 挂载安装、检查更新/热升级与发布验收并明确确认。

依赖：`P5-04`。

### 第五轮检查与打包记录（2026-12-01）

- 私钥仓库安全扫描：`NO_PRIVATE_KEY_IN_REPO`（仓库内无任何 `.key`/`.pub` 文件或私钥内容），并在 `.gitignore` 新增 `*.key` / `*.key.pub`。
- `src-tauri/tauri.conf.json` 校验：`CONF_JSON_OK 152`（已去除终端复制带来的末尾 `%` 换行提示符，Ed25519 公钥 `92F6B9737CC57F76` 字节格式有效）。
- `pnpm exec tsc --noEmit && pnpm build`：通过（53 modules，`vite build` 250ms）。
- 前端单测：`src/dock-layout.test.ts`、`src/utils/focusTimer.test.ts`、`src/utils/devTools.test.ts`、`src/utils/updaterState.test.ts` 全部通过。
- `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（65 passed, 0 failed）。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --offline --lib`：通过（0 新增警告，仅保留原有 6 项历史警告）。
- 打包产出：
  - `Icon Manager_1.0.0_aarch64.dmg`：`9.56 MiB`（`9.6M`，因沙盒限制 `hdiutil` 设备，仅对该 `.dmg` 命令使用 `BypassSandbox` 构建）。
  - `Icon Manager.app`：`11.21 MiB`（目录 `11M`，标准沙盒构建，已保留 `Icon Manager P3-23.app` 与 `Icon Manager P4-07.app`）。
- 包内签名与安全核查：
  - `codesign --verify --deep --strict --verbose=2`：通过（`valid on disk`、`satisfies its Designated Requirement`）。
  - `plutil -lint` & `plutil -p`：`Info.plist: OK`，`CFBundleIdentifier => com.iconmanager.desktop`，`CFBundleShortVersionString => 1.0.0`，仅声明 `NSAppBundlesUsageDescription`。
  - 资源核查：`Contents/Resources/icon.icns` 与源码一致（`ICNS_OK`），内置图标目录共 74 张 PNG。
  - 安全字符串扫描：`src-tauri/src/` 与 `src/` 返回 `OWN_SOURCE_FORBIDDEN_NONE`；二进制核心 Dock/提权禁止词扫描返回 `BINARY_DOCK_PRIVILEGE_NONE`（`tauri-plugin-updater` 官方 crate 内部自带 Mac 自替换使用的 `osascript` / `objc2-osa-kit` 字符串除外，应用本身未申请自动化权限）。
