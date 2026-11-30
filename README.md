# Envo

**在自己的 Mac 和 Windows 电脑之间，加密同步开发配置。**

在公司配好了 `.env.local`，回家 clone 项目时，Git 只带回了代码。把两台电脑连接到同一个 Envo 保险库后，Envo 会在工作区里识别同一仓库，把已纳管的配置还原到项目目录。家里电脑需要单独用一个端口？给这个变量设置本机覆写就行。

[首次使用](#首次使用) · [自建同步服务](docs/deployment.md) · [从源码运行](#从源码运行) · [下载 PowerPoint 演示](docs/media/envo-tour.pptx?raw=true)

![Envo 五页功能演示：选择项目文件、匹配 SSH 与 HTTPS 仓库地址、在家里覆写端口，以及逐键处理同步冲突。](docs/media/envo-tour.gif)

## 哪些配置可以同步？

| 配置 | 例子 | 在 Envo 中怎么管理 |
| --- | --- | --- |
| 项目环境变量 | `.env`、`.env.local` | 按键编辑，为每个变量选择共享值、本机覆写或本机忽略，也可以指定仅在 macOS 或 Windows 生效。 |
| 项目中的其他文件 | `config.local.json`、`application-local.yml`、证书文件 | 在项目中选择「添加已有文件」，或设置 Glob 规则自动发现。内容按整个文件同步。 |
| 多个项目共用的变量 | Shell 或开发工具读取的 Token | 在「全局环境变量」中管理。macOS 通过 `~/.zshrc` 加载 `~/.envo/env.sh`，可选同步到 `launchctl`。Windows 写入当前用户的 `HKCU\Environment`。 |

## 首次使用

1. **准备同步服务和桌面端。** 按[部署指南](docs/deployment.md)部署自己的 Cloudflare Worker，记下服务地址和初始化口令 `SETUP_TOKEN`。桌面端可以[从源码运行或打包](#从源码运行)。
2. **在第一台电脑创建保险库。** 打开 Envo，输入服务地址，点击「连接服务」。用初始化口令、设备名和主密码创建保险库，将显示的恢复密钥单独保存。
3. **选择一个项目。** 在「项目」中点击「绑定本地目录」，确认需要同步的文件并启用「自动同步」。也可以从托盘点「立即同步」，查看最近一次同步时间。
4. **在另一台电脑还原配置。** 用相同服务地址和主密码登录，在「项目」中添加工作区，把同一仓库 clone 到该工作区。Envo 按 Git remote 匹配项目，支持 SSH 和 HTTPS 两种地址。没有 Git remote 的目录可以在「项目设置」中手动绑定。

**试一次本机覆写。** 例如项目共享 `PORT=3000`，但家里的 3000 端口已被占用。在家里打开 Envo，将 `PORT` 的「本机策略」改为「仅本机覆写」，输入 `3001` 并保存同步。家里项目得到 `PORT=3001`，使用共享值的电脑继续使用 `3000`。

## 两台电脑同时修改时

- **改了不同的变量**，Envo 依据共同基线自动合并。若两边把同一个变量改成不同的值，可在「同步冲突」里对照基线、本地和远端，逐键选择或填写新值。
- **改了同一份普通文件**，可保留本地版本、备份本地后使用远端版本，或另存副本。
- **想撤回一次修改**，打开文件的版本历史，预览后恢复。自建服务默认给每个配置项保留最近 50 个版本。

## 加密与设备管理

配置内容、项目名、Git remote 和文件路径均在客户端加密。主密码通过 Argon2id 和 HKDF-SHA256 派生用途独立的密钥，配置使用 AES-256-GCM 信封加密。Worker 通过盲索引匹配项目，D1 保存加密元数据、索引与同步记录，R2 保存配置密文和历史版本。

平时可从菜单栏或通知区域查看项目数、冲突数和最近同步时间，也可直接锁定保险库。设备丢失时，可在另一台设备的「设备与安全」中吊销其访问权限。归还电脑前，可在该电脑上执行本机擦除。恢复密钥用于忘记主密码时恢复保险库。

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

<details>
<summary><strong>用 CLI 或 AI 助手检查 .env 键名</strong></summary>

在支持项目 Skill 的客户端，可以直接问「对照 .env.example，我的 .env.local 缺哪些键？」。命令行工具也能列出键名、检查缺项和创建空值模板。已有模板会保留。参见 [Envo Skill](.agents/skills/envo/SKILL.md)。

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

</details>

<details>
<summary><strong>仓库结构</strong></summary>

| 目录 | 职责 |
| --- | --- |
| [apps/desktop](apps/desktop) | Tauri 桌面端、React 工作区和托盘 |
| [apps/server](apps/server) | Cloudflare Workers 同步 API、D1 迁移和 R2 存储 |
| [packages/protocol](packages/protocol) | 客户端与服务端共享的 API 契约 |
| [crates/envo-crypto](crates/envo-crypto) | 密钥派生、信封加密、盲索引和恢复密钥 |
| [crates/envo-dotenv](crates/envo-dotenv) | dotenv 解析、按设备生成配置、三方合并和 CLI |
| [crates/envo-platform](crates/envo-platform) | Git 工作区发现、系统钥匙串和全局变量写入 |
| [crates/envo-sync](crates/envo-sync) | 本地缓存、文件监听和同步引擎 |

</details>
