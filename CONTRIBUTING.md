# 参与 Envo 开发

从 GitHub Fork 仓库，在自己的分支上修改，然后向 `kurtloong/envo` 的 `main` 发起 Pull Request。已有写入权限的协作者也可以使用仓库内的分支。PR 中请说明用户能观察到什么变化、如何复现和验证。涉及界面时可附截图，请遮盖环境变量值和个人路径。

## 本地检查

在仓库根目录执行以下命令。运行桌面端需要安装对应平台的 [Tauri 系统依赖](https://v2.tauri.app/start/prerequisites/)。

```sh
mise trust
mise install
mise exec -- pnpm install --frozen-lockfile
mise run test
mise run lint
mise run build:desktop
```

PR 的 CI 使用只读仓库权限，测试使用本地数据。GitHub 可能要求维护者批准首次贡献者的工作流。请先审查提交中的工作流和构建脚本，再批准运行。所有测试、两个 macOS 架构的 DMG、Windows x64 的 EXE 和 MSI、校验和均通过后，汇总检查 `CI passed` 会变绿。安装包及 SHA-256 清单可在 Actions 运行页下载，保留 7 天。

## 发布桌面版本

1. 在 PR 中更新三个桌面版本字段：`apps/desktop/package.json`、`apps/desktop/src-tauri/Cargo.toml` 和 `apps/desktop/src-tauri/tauri.conf.json`。执行 `cargo check -p envo-desktop` 更新 `Cargo.lock` 并一起提交。版本采用三个整数，例如 `0.2.0`。
2. 合并 PR 后，从最新的 `main` 给已合并提交加标签。示例：

   ```sh
   git switch main
   git pull --ff-only
   git tag -a v0.2.0 -m "Envo v0.2.0"
   git push origin v0.2.0
   ```
3. 在 Actions 中查看 **Release Desktop Installers**。标签须匹配桌面版本，提交须属于 `main`。流程重新执行 CI，然后上传四个安装包及 `SHA256SUMS` 并公开 GitHub Release。若上传中断，重跑失败作业会补齐草稿。正式版本发布后，后续修复使用新版本号。
4. 如需演练，可在 Actions 中手动运行 **Release Desktop Installers**。手动运行会生成相同的安装包与校验和，发布步骤会跳过。

### macOS 分发签名

默认通过 GitHub Releases 分发时，Tauri 使用临时签名签署完整的应用包，无需 Apple 开发者账号。CI 挂载每个 DMG，验证实际应用的架构和签名。临时签名可用于校验应用完整性；在其他 Mac 上首次打开时，系统仍可能提示无法验证开发者，受管设备也可能限制运行。

如需 Apple 验证的站外分发，在 **Settings → Secrets and variables → Actions** 配置下列 Secrets，然后将仓库变量 `MACOS_NOTARIZE` 设为 `true`。启用后，正式标签使用 Developer ID Application 签名并提交 Apple 公证。票据和 Gatekeeper 评估均通过后发布；启用时缺少凭据会导致发布失败。

| 名称 | 值 |
| --- | --- |
| `APPLE_CERTIFICATE` | 含 Developer ID Application 私钥的 .p12 文件的 Base64 编码 |
| `APPLE_CERTIFICATE_PASSWORD` | 导出 .p12 时设置的密码 |
| `APPLE_ID` | 用于公证的 Apple 开发者账户邮箱 |
| `APPLE_PASSWORD` | 为公证生成的 Apple 应用专用密码 |
| `APPLE_TEAM_ID` | 签发该证书的开发团队 ID |

Windows 构建当前未配置 Authenticode 签名。Cloudflare 服务部署独立于桌面发布，见[部署指南](docs/deployment.md)。
