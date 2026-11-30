import { useState } from "react";
import { Check, Copy, KeyRound, RefreshCw, ShieldAlert } from "lucide-react";
import { VaultLayout } from "./VaultLayout";
import { api } from "../lib/api";
import { useAppStore } from "../store/useAppStore";

export function OnboardingView({
  onBackupPending,
}: {
  onBackupPending: (pending: boolean) => void;
}) {
  const appState = useAppStore((s) => s.appState);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const pushToast = useAppStore((s) => s.pushToast);

  const isRevoked = appState?.lock_state === "revoked";
  const [serverUrl, setServerUrl] = useState(
    appState?.config.server_url ?? "http://127.0.0.1:8787",
  );
  const [checkedInitialized, setCheckedInitialized] = useState<boolean | null>(
    null,
  );
  const [checking, setChecking] = useState(false);

  const [mode, setMode] = useState<"normal" | "recover">("normal");
  const [deviceName, setDeviceName] = useState(
    appState?.config.device_name ?? "My-Mac",
  );
  const [setupToken, setSetupToken] = useState("");
  const [masterPassword, setMasterPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [recoveryInput, setRecoveryInput] = useState("");
  const [submitting, setSubmitting] = useState(false);

  // Post-init recovery key backup step
  const [generatedRecoveryKey, setGeneratedRecoveryKey] = useState<
    string | null
  >(null);
  const [recoveryConfirmed, setRecoveryConfirmed] = useState(false);
  const [copied, setCopied] = useState(false);

  async function handleCheckServer() {
    if (!serverUrl.trim()) return;
    setChecking(true);
    try {
      const status = await api.checkServerStatus(serverUrl.trim());
      setCheckedInitialized(status.initialized);
    } catch (err) {
      pushToast("error", `连接服务端失败：${String(err)}`);
    } finally {
      setChecking(false);
    }
  }

  async function handleInit(e: React.FormEvent) {
    e.preventDefault();
    if (masterPassword.length < 8) {
      pushToast("error", "主密码长度至少需要 8 位");
      return;
    }
    if (masterPassword !== confirmPassword) {
      pushToast("error", "两次输入的主密码不一致");
      return;
    }
    setSubmitting(true);
    onBackupPending(true);
    try {
      const recKey = await api.initVault(
        serverUrl.trim(),
        setupToken.trim(),
        deviceName.trim(),
        masterPassword,
      );
      setGeneratedRecoveryKey(recKey);
    } catch (err) {
      onBackupPending(false);
      pushToast("error", `初始化失败：${String(err)}`);
    } finally {
      setSubmitting(false);
    }
  }

  async function handleLogin(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      await api.loginDevice(
        serverUrl.trim(),
        deviceName.trim(),
        masterPassword,
      );
      pushToast("success", "登录成功，已解锁保险库");
      await refreshAll();
    } catch (err) {
      pushToast("error", `登录失败：${String(err)}`);
    } finally {
      setSubmitting(false);
    }
  }

  async function handleRecover(e: React.FormEvent) {
    e.preventDefault();
    if (masterPassword.length < 8) {
      pushToast("error", "新主密码长度至少需要 8 位");
      return;
    }
    if (masterPassword !== confirmPassword) {
      pushToast("error", "两次输入的新主密码不一致");
      return;
    }
    setSubmitting(true);
    try {
      await api.recoverVaultWithKey(
        serverUrl.trim(),
        recoveryInput.trim(),
        masterPassword,
        deviceName.trim(),
      );
      pushToast("success", "主密码已通过恢复密钥重置并登录");
      await refreshAll();
    } catch (err) {
      pushToast("error", `恢复失败：${String(err)}`);
    } finally {
      setSubmitting(false);
    }
  }

  async function handleWipeRevoked() {
    await api.secureWipeDevice(false);
    await refreshAll();
  }

  if (generatedRecoveryKey) {
    return (
      <VaultLayout
        title="备份恢复密钥"
        description="保险库已创建。忘记主密码时，需要用这组密钥恢复数据。"
      >
        <div className="my-5 rounded-md border border-line bg-surface p-4">
          <div className="mb-2 flex items-center justify-between text-xs text-muted">
            <span>Recovery Key (请存放在密码管理器或离线安全处)</span>
            <button
              type="button"
              onClick={() => {
                navigator.clipboard.writeText(generatedRecoveryKey);
                setCopied(true);
                setTimeout(() => setCopied(false), 2000);
              }}
              className="inline-flex items-center gap-1 rounded-md bg-wash px-2 py-1 text-body hover:bg-selected"
            >
              {copied ? (
                <>
                  <Check className="h-3.5 w-3.5 text-success" />
                  已复制
                </>
              ) : (
                <>
                  <Copy className="h-3.5 w-3.5" />
                  复制
                </>
              )}
            </button>
          </div>
          <code className="block break-all font-mono text-sm leading-relaxed text-success">
            {generatedRecoveryKey}
          </code>
        </div>

        <label className="mb-5 flex cursor-pointer items-center gap-2.5 text-sm text-body">
          <input
            type="checkbox"
            checked={recoveryConfirmed}
            onChange={(e) => setRecoveryConfirmed(e.target.checked)}
            className="h-4 w-4 rounded border-line bg-wash text-ink"
          />
          我已妥善保存恢复密钥，明白服务端无法代为找回主密码
        </label>

        <button
          type="button"
          disabled={!recoveryConfirmed}
          onClick={async () => {
            await refreshAll();
            onBackupPending(false);
          }}
          className="w-full rounded-md bg-ink py-2.5 text-sm font-medium text-white transition hover:bg-strong disabled:cursor-not-allowed disabled:opacity-40"
        >
          进入 Envo
        </button>
      </VaultLayout>
    );
  }

  const title =
    checkedInitialized === null
      ? "连接保险库"
      : !checkedInitialized
        ? "创建保险库"
        : mode === "recover"
          ? "恢复保险库"
          : "登录保险库";
  return (
    <VaultLayout
      title={title}
      description={
        checkedInitialized === null
          ? "输入 Envo 同步服务的地址，连接这台设备。"
          : undefined
      }
    >
      {isRevoked && (
        <div className="mb-5 rounded-md border border-danger-line bg-danger-wash p-4 text-sm text-danger">
          <div className="flex items-start gap-2.5">
            <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-danger" />
            <div>
              <p className="font-medium">当前设备访问权限已被远程吊销</p>
              <p className="mt-1 text-xs text-danger">
                本地密钥与凭据已清除。你可以重新登录授权，或重置本地配置。
              </p>
              <button
                type="button"
                onClick={handleWipeRevoked}
                className="mt-2 rounded-lg bg-danger px-3 py-1 text-xs font-medium text-white hover:bg-danger"
              >
                清理本地状态并重新开始
              </button>
            </div>
          </div>
        </div>
      )}

      {checkedInitialized === null ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            handleCheckServer();
          }}
        >
          <label htmlFor="server-url" className="block text-sm font-medium">
            同步服务地址
          </label>
          <input
            id="server-url"
            type="url"
            autoFocus
            required
            disabled={checking}
            value={serverUrl}
            onChange={(e) => setServerUrl(e.target.value)}
            placeholder="https://envo.your-domain.workers.dev"
            className="field mt-2 w-full font-mono"
          />
          <button
            className="action primary mt-4 w-full"
            disabled={checking || !serverUrl.trim()}
          >
            {checking && <RefreshCw size={14} className="animate-spin" />}
            {checking ? "正在连接…" : "连接服务"}
          </button>
        </form>
      ) : (
        <>
          <div className="mb-5 flex items-center justify-between gap-3 border-b border-line pb-4">
            <span className="truncate font-mono text-xs text-muted">
              {serverUrl}
            </span>
            <button
              type="button"
              disabled={submitting}
              onClick={() => {
                setCheckedInitialized(null);
                setMode("normal");
                setMasterPassword("");
                setConfirmPassword("");
                setSetupToken("");
                setRecoveryInput("");
              }}
              className="shrink-0 text-xs underline"
            >
              更改地址
            </button>
          </div>
          <form
            onSubmit={
              !checkedInitialized
                ? handleInit
                : mode === "normal"
                  ? handleLogin
                  : handleRecover
            }
            className="space-y-4"
          >
            <div>
              <label
                htmlFor="deviceName"
                className="mb-1 block text-xs font-medium text-body"
              >
                当前设备名称
              </label>
              <input
                type="text"
                required
                id="deviceName"
                value={deviceName}
                onChange={(e) => setDeviceName(e.target.value)}
                placeholder="例如：公司 MacBook Pro / 家里 Windows 台式机"
                className="w-full rounded-md border border-line bg-surface px-3 py-2 text-sm text-ink outline-none focus:border-strong"
              />
            </div>

            {!checkedInitialized && (
              <div>
                <label
                  htmlFor="setupToken"
                  className="mb-1 block text-xs font-medium text-body"
                >
                  Setup Token（Worker 环境变量中的初始化口令）
                </label>
                <input
                  type="password"
                  required
                  id="setupToken"
                  value={setupToken}
                  onChange={(e) => setSetupToken(e.target.value)}
                  placeholder="输入部署时配置的 SETUP_TOKEN"
                  className="w-full rounded-md border border-line bg-surface px-3 py-2 text-sm text-ink outline-none focus:border-strong"
                />
              </div>
            )}

            {checkedInitialized && mode === "recover" && (
              <div>
                <label
                  htmlFor="recoveryInput"
                  className="mb-1 block text-xs font-medium text-body"
                >
                  恢复密钥 (Recovery Key)
                </label>
                <input
                  type="text"
                  required
                  id="recoveryInput"
                  value={recoveryInput}
                  onChange={(e) => setRecoveryInput(e.target.value)}
                  placeholder="ENVO-XXXX-XXXX-..."
                  className="w-full rounded-md border border-line bg-surface px-3 py-2 font-mono text-sm text-ink outline-none focus:border-strong"
                />
              </div>
            )}

            <div>
              <label
                htmlFor="masterPassword"
                className="mb-1 block text-xs font-medium text-body"
              >
                {checkedInitialized && mode === "recover"
                  ? "设置新主密码"
                  : "主密码 (Master Password)"}
              </label>
              <div className="relative">
                <KeyRound className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-muted" />
                <input
                  type="password"
                  required
                  id="masterPassword"
                  value={masterPassword}
                  onChange={(e) => setMasterPassword(e.target.value)}
                  placeholder="仅在本地派生密钥，绝不上传明文"
                  className="w-full rounded-md border border-line bg-surface py-2 pl-9 pr-3 text-sm text-ink outline-none focus:border-strong"
                />
              </div>
            </div>

            {(!checkedInitialized || mode === "recover") && (
              <div>
                <label
                  htmlFor="confirmPassword"
                  className="mb-1 block text-xs font-medium text-body"
                >
                  确认主密码
                </label>
                <input
                  type="password"
                  required
                  id="confirmPassword"
                  value={confirmPassword}
                  onChange={(e) => setConfirmPassword(e.target.value)}
                  placeholder="再次输入主密码"
                  className="w-full rounded-md border border-line bg-surface px-3 py-2 text-sm text-ink outline-none focus:border-strong"
                />
              </div>
            )}

            <button
              type="submit"
              disabled={submitting}
              className="w-full rounded-md bg-ink py-2.5 text-sm font-medium text-white transition hover:bg-strong disabled:opacity-50"
            >
              {submitting
                ? "处理中（Argon2id 密钥派生）..."
                : !checkedInitialized
                  ? "初始化端到端加密保险库"
                  : mode === "normal"
                    ? "登录并同步此设备"
                    : "重置主密码并登录"}
            </button>
          </form>
          {checkedInitialized && (
            <button
              type="button"
              disabled={submitting}
              className="mt-5 text-xs text-body underline underline-offset-4"
              onClick={() => {
                setMode(mode === "normal" ? "recover" : "normal");
                setMasterPassword("");
                setConfirmPassword("");
                setRecoveryInput("");
              }}
            >
              {mode === "normal"
                ? "忘记主密码？使用恢复密钥"
                : "返回主密码登录"}
            </button>
          )}
        </>
      )}
    </VaultLayout>
  );
}
