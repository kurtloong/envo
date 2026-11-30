<h1 align="center"><img src="apps/desktop/src-tauri/icons/128x128.png" width="52" alt="" valign="middle"> Envo</h1>

<p align="center"><strong>让 .env 跟着项目走。</strong></p>
<p align="center">
  在 Mac 和 Windows 之间同步开发配置。换台电脑克隆仓库，Envo 会认出项目，<br>
  把环境变量和本地配置文件还原到位。文件在设备上加密，同步服务由你自己托管。
</p>
<p align="center">
  <strong><a href="https://kurtloong.github.io/envo/">产品主页</a></strong> &nbsp; · &nbsp;
  <a href="#开始使用">获取桌面端</a> &nbsp; · &nbsp;
  <a href="docs/deployment.md">部署同步服务</a> &nbsp; · &nbsp;
  <a href="docs/development.md">开发文档</a>
</p>

<p align="center"><a href="docs/media/workspace.webp"><img src="docs/media/workspace.webp" width="1000" alt="Envo 的项目工作区。左侧切换项目，中间按文件编辑环境变量，右下角是菜单栏里的同步与锁定面板。"></a></p>

## 用 Envo 管理开发环境

<table>
<tr>
<td width="44%" valign="middle">

### 换台电脑，接着开发

在公司把 `.env.local` 和 `config.local.json` 加入项目。回家登录同一个保险库，将仓库克隆到已添加的工作区。即使一边用 SSH、一边用 HTTPS，Envo 也能匹配仓库并还原文件。

</td>
<td width="56%"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/repo-sync-still.png"><img src="docs/media/repo-sync.webp" width="100%" alt="流程示意：在家里的电脑克隆 web-console，进入目录，同步后可以看到 .env.local 和 config.local.json。"></picture></td>
</tr>
<tr>
<td valign="middle">

### 给这台电脑留一个例外

办公室连接共享 API，家里的电脑要连本地服务。在编辑器里将 `API_ENDPOINT` 设为「仅本机覆写」，其他设备继续使用共享地址。每个键也可以限定平台或在本机忽略。

</td>
<td><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/device-override-still.png"><img src="docs/media/device-override.webp" width="100%" alt="变量编辑器局部，API_ENDPOINT 的本机策略已切换为仅本机覆写，共享值仍然保留。"></picture></td>
</tr>
<tr>
<td valign="middle">

### 同一个键改了两次，由你选

两端分别修改不同的变量时，Envo 自动合并。若都改了 `LOG_LEVEL`，打开「同步冲突」就能对照基线、本地和远端值。需要找回昨天的配置时，从文件历史里预览并恢复。

</td>
<td><img src="docs/media/conflict.webp" width="100%" alt="冲突示例：LOG_LEVEL 的共同基线为 info，本机改为 debug，远端改为 warn。"></td>
</tr>
</table>

项目以外的 Token 可以放进「全局环境变量」，供本机多个项目使用。日常查看同步时间、手动同步或锁定保险库，点菜单栏或通知区域里的 Envo 图标即可。

## 开始使用

| 你的电脑 | 安装包 |
| --- | --- |
| macOS · Apple 芯片 | macOS arm64 的 `.dmg` |
| macOS · Intel 芯片 | macOS x64 的 `.dmg` |
| Windows · x64 | `.exe` 或 `.msi` |

在 [GitHub Releases](https://github.com/kurtloong/envo/releases) 查看正式版本，也可以从[成功的 CI 构建](https://github.com/kurtloong/envo/actions/workflows/ci.yml)取得测试安装包，或[直接从源码运行](docs/development.md)。

1. **部署自己的同步服务。** 按[部署指南](docs/deployment.md)创建 Cloudflare Worker、D1 和 R2，记下服务地址与一次性初始化口令。
2. **连接第一台电脑。** 在 Envo 输入服务地址，用初始化口令创建保险库，保存恢复密钥。到「项目」里绑定本地目录，选择要同步的配置。
3. **连接另一台电脑。** 用相同的服务地址和主密码登录，添加代码所在的工作区。在工作区内克隆仓库后，Envo 会在同步时还原配置。非 Git 目录可以手动绑定。

<details>
<summary><strong>哪些数据会发送到服务端？</strong></summary>

设备使用 AES-256-GCM 加密配置内容、项目名、Git remote 和文件路径。服务端用盲索引匹配项目，D1 存放索引、加密元数据和同步记录，R2 存放配置密文及历史版本。默认每个配置项保留最近 50 个版本。

主密码在客户端通过 Argon2id 与 HKDF-SHA256 派生密钥。忘记主密码时可以使用恢复密钥。设备丢失时，可在另一台设备的「设备与安全」中吊销其访问权限。

</details>

[本地开发与构建](docs/development.md) · [CLI 与 MCP](docs/development.md#cli-与-mcp) · [参与贡献](CONTRIBUTING.md)
