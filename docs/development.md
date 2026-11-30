# 本地开发与工具

## 从源码运行

在仓库根目录使用 [mise](https://mise.jdx.dev/) 安装项目锁定的 Node、pnpm 和 Rust 工具链。桌面构建还需要本机的 [Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/)。

```sh
mise trust
mise install
mise run setup
```

**终端一 · 本地同步服务**

在 `apps/server/.dev.vars` 中设置一行 `SETUP_TOKEN=dev-setup-token`，供本机首次创建保险库使用。然后初始化本地 D1 并启动 Worker。

```sh
mise exec -- pnpm --filter @envo/server exec wrangler d1 migrations apply envo-db --local
mise run dev:server
```

**终端二 · 桌面客户端**

```sh
mise run dev:desktop
```

在桌面端连接本地 Worker（默认 `http://127.0.0.1:8787`）。跨设备使用时，两端都需要填写同一个可访问的服务地址。

| 开发任务 | 命令 |
| --- | --- |
| 运行 Rust 与服务端测试 | `mise run test` |
| 运行 Clippy 和 TypeScript 类型检查 | `mise run lint` |
| 构建当前平台的桌面安装包 | `mise run build:desktop` |

## CLI 与 MCP

在支持项目 Skill 的客户端，可以直接问「对照 .env.example，我的 .env.local 缺哪些键？」。命令行工具也能列出键名、检查缺项和创建空值模板。已有模板会保留。参见 [Envo Skill](../.agents/skills/envo/SKILL.md)。

```sh
cargo install --path crates/envo-dotenv --bin envo-env
envo-env keys .env.local
envo-env missing .env.example .env.local
envo-env template .env.local .env.example
```

支持 stdio MCP 的客户端可以使用以下配置。先安装上述 CLI 和 uv，再将路径换成本机绝对路径。Windows 可使用正斜杠，CLI 文件名为 `envo-env.exe`。uv 会在首次启动时安装 Python MCP SDK。

```json
{
  "mcpServers": {
    "envo": {
      "command": "uv",
      "args": [
        "run", "--script", "/path/to/envo/.agents/skills/envo/scripts/mcp_server.py",
        "--cli", "/absolute/path/to/envo-env",
        "--file", "/project/.env.local",
        "--example", "/project/.env.example"
      ]
    }
  }
}
```

每个连接使用配置里指定的一对本地文件。列出和比较操作只返回键名，生成的模板将所有值留空。保险库解锁和跨设备同步通过桌面端操作。

## 仓库结构

| 目录 | 职责 |
| --- | --- |
| [apps/desktop](../apps/desktop) | Tauri 桌面端、React 工作区和托盘 |
| [apps/server](../apps/server) | Cloudflare Workers 同步 API、D1 迁移和 R2 存储 |
| [packages/protocol](../packages/protocol) | 客户端与服务端共享的 API 契约 |
| [crates/envo-crypto](../crates/envo-crypto) | 密钥派生、信封加密、盲索引和恢复密钥 |
| [crates/envo-dotenv](../crates/envo-dotenv) | dotenv 解析、按设备生成配置、三方合并和 CLI |
| [crates/envo-platform](../crates/envo-platform) | Git 工作区发现、系统钥匙串和全局变量写入 |
| [crates/envo-sync](../crates/envo-sync) | 本地缓存、文件监听和同步引擎 |
