# Envo 服务端零运维部署指南（Cloudflare Workers + D1 + R2）

Envo 的同步服务端设计为完全无状态的 Cloudflare Workers 应用，使用 D1（SQLite）存储加密后的元数据与同步游标，使用 R2 存储端到端加密的配置密文与历史版本快照。个人多设备同步日常运行完全可落在 Cloudflare 免费额度内。

---

## 1. 前置准备

1. 注册或登录 Cloudflare 账号，并开通 **R2**（个人用量免费额度包含 10GB 存储与免费出站流量）。
2. 确保本地已通过 `mise install` 安装工具链并执行 `mise run setup`。
3. 登录 Wrangler CLI：

```bash
mise exec -- pnpm --filter @envo/server exec wrangler login
```

---

## 2. 创建 D1 数据库与 R2 存储桶

```bash
# 创建 D1 数据库
mise exec -- pnpm --filter @envo/server exec wrangler d1 create envo-db --location apac

# 创建 R2 存储桶
mise exec -- pnpm --filter @envo/server exec wrangler r2 bucket create envo-blobs --location apac
```

仓库的 Worker 配置使用香港区域提示 `aws:ap-east-1`。D1 和 R2 的 `apac` 是亚太位置偏好，具体机房由 Cloudflare 分配。

将第一条命令输出的 `database_id` 填入 [apps/server/wrangler.toml](../apps/server/wrangler.toml) 中的 `[[d1_databases]]` 配置段：

```toml
[[d1_databases]]
binding = "DB"
database_name = "envo-db"
database_id = "<你的-d1-database-id>"
migrations_dir = "migrations"
```

---

## 3. 应用数据库迁移与配置初始化口令

1. 应用远程 D1 迁移脚本：

```bash
mise exec -- pnpm --filter @envo/server exec wrangler d1 migrations apply envo-db --remote
```

2. 设置一次性 Vault 初始化口令 `SETUP_TOKEN`（请使用高强度随机字符串；首台设备完成 Vault 初始化后注册入口会自动永久关闭）：

```bash
mise exec -- pnpm --filter @envo/server exec wrangler secret put SETUP_TOKEN
```

---

## 4. 部署 Worker

```bash
mise run deploy:server
```

部署完成后，终端会输出类似 `https://envo-server.<your-subdomain>.workers.dev` 的地址（也可在 Cloudflare 控制台绑定自定义域名）。

---

## 5. 客户端首次接入流程

1. 打开 **Envo 桌面客户端**，输入你的 Worker URL 并点击 **检测连接**。
2. **首台设备（如公司设备 A）**：输入部署时配置的 `SETUP_TOKEN`、设备名称和主密码，点击初始化。初始化完成后务必复制并妥善保存屏幕展示的 **恢复密钥（Recovery Key，格式为 `ENVO-...`）**。
3. **其他设备（如家里设备 B / 出差设备 C）**：输入相同的 Worker URL，检测连接后直接输入**主密码**登录即可。在客户端添加代码工作区根目录后，新 clone 下来的项目会自动根据 Git Remote 指纹匹配并还原本地配置。

---

## 安全与运维建议

- **自定义域名与 WAF**：建议绑定个人自定义域名，并在 Cloudflare Dashboard 为 `/api/v1/auth/login` 与 `/api/v1/auth/recover` 开启基础速率限制（Rate Limiting）防止暴力枚举。
- **离职或设备丢失**：在任意正常设备上进入 **设备与安全** 页面，点击对应设备的 **远程吊销**；若归还公司电脑，可在该设备上使用 **安全擦除本机** 一键吊销 Token、清空钥匙串与托管文件。
- **备份**：由于加密历史版本保存在 R2、结构化状态在 D1，且所有密钥由你的主密码或恢复密钥派生的 `VaultKey` 保护，换机时只需在新设备登录主密码即可恢复全部数据。
