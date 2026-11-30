# Envo

**面向个人多设备（公司设备 A / 家里设备 B / 出差设备 C）的端到端零知识加密环境变量与本地敏感配置同步工具。**

当你在公司设备 A 调好几十个环境变量、本地配置文件或系统全局 Token 并推送业务代码后，回到家打开设备 B `git clone` 或拉取代码，Envo 客户端会自动识别项目并将 `.env*`、任意本地敏感配置（如 `config.local.json`、`application-local.yml`、`*.pem`）以及系统/Shell 全局环境变量无缝还原到位。

---

## 核心特性

- **端到端零知识加密（E2EE）**：
  - 主密码在本地经 `Argon2id` + `HKDF-SHA256` 派生出隔离的 `KEK`（绝不离开本机）与 `AuthKey`（服务端鉴权）。
  - 采用 `KEK / DEK` 信封加密（`AES-256-GCM` + 上下文 AAD 绑定），支持导出带校验和的 **恢复密钥（Recovery Key）** 与无痛修改主密码。
  - 项目名、Git Remote、文件路径均在本地加密；Cloudflare D1 仅存 `HMAC-SHA256` 盲索引，服务端连仓库名都看不到。
- **全形态覆盖**：
  - **项目 `.env*`**：无损解析与序列化、键值级三方自动合并、逐 Key 冲突可视化 Diff。
  - **任意本地敏感文件**：支持通过 Glob 规则自动发现或手动勾选/拖入，保留 `0600` 权限、文本预览与哈希冲突保护。
  - **系统 / Shell 全局环境变量**：macOS 自动写入 `0600` 权限的 `~/.envo/env.sh` 挂载至 `~/.zshrc`（并可选同步 `launchctl setenv` 供 IDE 读取）；Windows 写入当前用户注册表 `HKCU\Environment` 并广播 `WM_SETTINGCHANGE`。保护 `PATH` 等系统关键变量，支持一键干净卸载。
- **跨设备/跨系统防互冲**：
  - 每个 Key 支持 **平台作用域（全平台 / 仅 macOS / 仅 Windows）** 与 **本机策略（共享基础值 / 仅本机覆写 / 本机忽略）**。修改已开启本机覆写的 Key 不会污染其他设备。
- **Git 工作区自动发现与零运维云端**：
  - 归一化 Git Remote 指纹（自动忽略 SSH/HTTPS 协议差异），新 `git clone` 的项目自动识别并还原配置；非 Git 目录支持手动绑定。
  - 服务端部署在 **Cloudflare Workers + D1 + R2**，支持每项目 50 版历史快照回滚与远程一键吊销设备 / 离职安全擦除。

---

## Monorepo 结构

```text
envo/
├── mise.toml                 # 统一开发环境（Node 22.23.2 / pnpm 9.15.9 / Rust 1.100.1）与任务脚本
├── crates/
│   ├── envo-crypto/      # Argon2id, HKDF, KEK/DEK 信封, AES-256-GCM, 盲索引, RecoveryKey
│   ├── envo-dotenv/      # 无损 .env 解析/渲染, 分层合成, 键值级三方合并
│   ├── envo-platform/    # Git 指纹, 工作区扫描, 原生钥匙串, macOS/Windows 全局环境变量托管
│   └── envo-sync/        # 本地加密缓存与基线库, 回声抑制文件监听, 同步状态机, API 客户端
├── packages/
│   └── protocol/             # 共享 REST API TypeScript 契约
└── apps/
    ├── server/               # Cloudflare Workers (Hono + D1 + R2) 零知识同步服务端
    └── desktop/              # Tauri v2 (Rust + React/TypeScript + Tailwind CSS) 托盘桌面客户端
```

---

## 本地开发指南（使用 `mise` 管理环境）

本项目使用 [`mise`](https://mise.jdx.dev/) 统一锁定 Node、pnpm 和 Rust 工具链版本：

```bash
# 1. 信任并安装 mise.toml 中声明的全部工具链
mise trust
mise install

# 2. 安装 JS/TS 依赖并验证工具链
mise run setup

# 3. 运行全量测试（Rust Workspace + Server Vitest 集成测试）
mise run test

# 4. 运行 Clippy 与 TypeScript 类型检查
mise run lint
```

### 启动本地开发

```bash
# 终端 1：初始化本地 D1 数据库并启动 Cloudflare Workers 本地服务端
mise exec -- pnpm --filter @envo/server exec wrangler d1 migrations apply envo-db --local
mise exec -- sh -c 'echo "SETUP_TOKEN=dev-setup-token" > apps/server/.dev.vars'
mise run dev:server

# 终端 2：启动 Tauri v2 桌面端开发模式
mise run dev:desktop
```

### 打包桌面安装包

```bash
mise run build:desktop
```

---

## 部署自建服务端（Cloudflare Workers 零运维）

详细步骤请查看 [部署文档 (docs/deployment.md)](docs/deployment.md)。
