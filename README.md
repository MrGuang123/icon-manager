# Tauri + React + Typescript

## 本地 macOS 测试包

运行 `pnpm build:local` 后，从 `src-tauri/target/release/bundle/macos/Icon Manager.app` 打开应用。此命令仅对本地生成的 Icon Manager 使用临时签名，不是 Apple 开发者签名或公证。重新构建后 macOS 可能再次要求授权。

应用或恢复其他 App 的图标时，macOS 可能通知用户在「隐私与安全性 → App 管理」中授权。该权限允许应用管理其他应用，是否授权由用户决定。

应用不刷新程序坞，也不修改 Dock 固定项。新增有对应内置素材的应用时，会自动加入该应用的 PNG 和 ICNS。

This template should help get you started developing with Tauri, React and Typescript in Vite.

## Recommended IDE Setup

- [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)
