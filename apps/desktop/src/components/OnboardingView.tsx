import { useState } from "react";
import {
  Check,
  Copy,
  KeyRound,
  RefreshCw,
  Server,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import { api } from "../lib/api";
import { useAppStore } from "../store/useAppStore";

export function OnboardingView() {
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
      pushToast(
        "info",
        status.initialized
          ? "检测到已初始化的保险库，请输入主密码登录"
          : "服务器尚未初始化，请填写 Setup Token 创建保险库",
      );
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
    try {
      const recKey = await api.initVault(
        serverUrl.trim(),
        setupToken.trim(),
        deviceName.trim(),
        masterPassword,
      );
      setGeneratedRecoveryKey(recKey);
    } catch (err) {
      pushToast("error", `初始化失败：${String(err)}`);
    } finally {
      setSubmitting(false);
    }
  }

  async function handleLogin(e: React.FormEvent) {
    e.preventDefault();
    setSubmitting(true);
    try {
      await api.loginDevice(serverUrl.trim(), deviceName.trim(), masterPassword);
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
      <div className="flex min-h-screen items-center justify-center bg-slate-950 p-6">
        <div className="w-full max-w-lg rounded-2xl border border-emerald-500/30 bg-slate-900 p-7 shadow-2xl">
          <div className="mb-4 flex items-center gap-3">
            <div className="rounded-xl bg-emerald-500/15 p-2.5 text-emerald-400">
              <ShieldCheck className="h-6 w-6" />
            </div>
            <div>
              <h1 className="text-lg font-semibold text-white">
                保险库创建成功 — 请立即备份恢复密钥
              </h1>
              <p className="text-xs text-slate-400">
                如果忘记主密码，这是唯一能找回所有端到端加密数据的凭证
              </p>
            </div>
          </div>

          <div className="my-5 rounded-xl border border-slate-700 bg-slate-950 p-4">
            <div className="mb-2 flex items-center justify-between text-xs text-slate-400">
              <span>Recovery Key (请存放在密码管理器或离线安全处)</span>
              <button
                type="button"
                onClick={() => {
                  navigator.clipboard.writeText(generatedRecoveryKey);
                  setCopied(true);
                  setTimeout(() => setCopied(false), 2000);
                }}
                className="inline-flex items-center gap-1 rounded-md bg-slate-800 px-2 py-1 text-slate-200 hover:bg-slate-700"
              >
                {copied ? (
                  <>
                    <Check className="h-3.5 w-3.5 text-emerald-400" />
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
            <code className="block break-all font-mono text-sm leading-relaxed text-emerald-300">
              {generatedRecoveryKey}
            </code>
          </div>

          <label className="mb-5 flex cursor-pointer items-center gap-2.5 text-sm text-slate-300">
            <input
              type="checkbox"
              checked={recoveryConfirmed}
              onChange={(e) => setRecoveryConfirmed(e.target.checked)}
              className="h-4 w-4 rounded border-slate-600 bg-slate-800 text-indigo-500"
            />
            我已妥善保存恢复密钥，明白服务端无法代为找回主密码
          </label>

          <button
            type="button"
            disabled={!recoveryConfirmed}
            onClick={() => refreshAll()}
            className="w-full rounded-xl bg-indigo-600 py-2.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-40"
          >
            进入 Envo
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex min-h-screen items-center justify-center bg-slate-950 p-6">
      <div className="w-full max-w-lg rounded-2xl border border-slate-800 bg-slate-900/90 p-7 shadow-2xl">
        <div className="mb-6 flex items-center gap-3">
          <div className="rounded-xl bg-indigo-500/15 p-2.5 text-indigo-400">
            <ShieldCheck className="h-6 w-6" />
          </div>
          <div>
            <h1 className="text-xl font-semibold text-white">Envo</h1>
            <p className="text-xs text-slate-400">
              端到端零知识加密 · 多设备环境变量与本地配置同步
            </p>
          </div>
        </div>

        {isRevoked && (
          <div className="mb-5 rounded-xl border border-rose-500/40 bg-rose-500/10 p-4 text-sm text-rose-200">
            <div className="flex items-start gap-2.5">
              <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-rose-400" />
              <div>
                <p className="font-medium">当前设备访问权限已被远程吊销</p>
                <p className="mt-1 text-xs text-rose-300/80">
                  本地密钥与凭据已清除。你可以重新登录授权，或重置本地配置。
                </p>
                <button
                  type="button"
                  onClick={handleWipeRevoked}
                  className="mt-2 rounded-lg bg-rose-600/80 px-3 py-1 text-xs font-medium text-white hover:bg-rose-500"
                >
                  清理本地状态并重新开始
                </button>
              </div>
            </div>
          </div>
        )}

        <div className="mb-5">
          <label className="mb-1.5 block text-xs font-medium text-slate-300">
            同步服务端地址 (Cloudflare Workers URL)
          </label>
          <div className="flex gap-2">
            <div className="relative flex-1">
              <Server className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-500" />
              <input
                type="url"
                value={serverUrl}
                onChange={(e) => {
                  setServerUrl(e.target.value);
                  setCheckedInitialized(null);
                }}
                placeholder="https://envo.your-domain.workers.dev"
                className="w-full rounded-xl border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm text-slate-100 outline-none focus:border-indigo-500"
              />
            </div>
            <button
              type="button"
              onClick={handleCheckServer}
              disabled={checking}
              className="inline-flex items-center gap-1.5 rounded-xl border border-slate-700 bg-slate-800 px-3.5 py-2 text-xs font-medium text-slate-200 hover:bg-slate-700 disabled:opacity-50"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${checking ? "animate-spin" : ""}`}
              />
              检测连接
            </button>
          </div>
        </div>

        {checkedInitialized !== null && (
          <>
            {checkedInitialized && (
              <div className="mb-4 flex rounded-xl bg-slate-950 p-1 text-xs">
                <button
                  type="button"
                  onClick={() => setMode("normal")}
                  className={`flex-1 rounded-lg py-1.5 font-medium transition ${
                    mode === "normal"
                      ? "bg-indigo-600 text-white"
                      : "text-slate-400 hover:text-slate-200"
                  }`}
                >
                  主密码登录
                </button>
                <button
                  type="button"
                  onClick={() => setMode("recover")}
                  className={`flex-1 rounded-lg py-1.5 font-medium transition ${
                    mode === "recover"
                      ? "bg-indigo-600 text-white"
                      : "text-slate-400 hover:text-slate-200"
                  }`}
                >
                  恢复密钥找回
                </button>
              </div>
            )}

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
                <label className="mb-1 block text-xs font-medium text-slate-300">
                  当前设备名称
                </label>
                <input
                  type="text"
                  required
                  value={deviceName}
                  onChange={(e) => setDeviceName(e.target.value)}
                  placeholder="例如：公司 MacBook Pro / 家里 Windows 台式机"
                  className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 outline-none focus:border-indigo-500"
                />
              </div>

              {!checkedInitialized && (
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-300">
                    Setup Token（Worker 环境变量中的初始化口令）
                  </label>
                  <input
                    type="password"
                    required
                    value={setupToken}
                    onChange={(e) => setSetupToken(e.target.value)}
                    placeholder="输入部署时配置的 SETUP_TOKEN"
                    className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 outline-none focus:border-indigo-500"
                  />
                </div>
              )}

              {checkedInitialized && mode === "recover" && (
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-300">
                    恢复密钥 (Recovery Key)
                  </label>
                  <input
                    type="text"
                    required
                    value={recoveryInput}
                    onChange={(e) => setRecoveryInput(e.target.value)}
                    placeholder="ENVO-XXXX-XXXX-..."
                    className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 font-mono text-sm text-slate-100 outline-none focus:border-indigo-500"
                  />
                </div>
              )}

              <div>
                <label className="mb-1 block text-xs font-medium text-slate-300">
                  {checkedInitialized && mode === "recover"
                    ? "设置新主密码"
                    : "主密码 (Master Password)"}
                </label>
                <div className="relative">
                  <KeyRound className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-500" />
                  <input
                    type="password"
                    required
                    value={masterPassword}
                    onChange={(e) => setMasterPassword(e.target.value)}
                    placeholder="仅在本地派生密钥，绝不上传明文"
                    className="w-full rounded-xl border border-slate-700 bg-slate-950 py-2 pl-9 pr-3 text-sm text-slate-100 outline-none focus:border-indigo-500"
                  />
                </div>
              </div>

              {(!checkedInitialized || mode === "recover") && (
                <div>
                  <label className="mb-1 block text-xs font-medium text-slate-300">
                    确认主密码
                  </label>
                  <input
                    type="password"
                    required
                    value={confirmPassword}
                    onChange={(e) => setConfirmPassword(e.target.value)}
                    placeholder="再次输入主密码"
                    className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-sm text-slate-100 outline-none focus:border-indigo-500"
                  />
                </div>
              )}

              <button
                type="submit"
                disabled={submitting}
                className="w-full rounded-xl bg-indigo-600 py-2.5 text-sm font-medium text-white transition hover:bg-indigo-500 disabled:opacity-50"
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
          </>
        )}
      </div>
    </div>
  );
}
