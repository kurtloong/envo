import { useCallback, useEffect, useState } from "react";
import {
  KeyRound,
  Laptop,
  RefreshCw,
  ShieldAlert,
  Trash2,
} from "lucide-react";
import { api } from "../lib/api";
import type { DeviceView } from "../lib/types";
import { useAppStore } from "../store/useAppStore";

export function DevicesSecurityView() {
  const refreshAll = useAppStore((s) => s.refreshAll);
  const pushToast = useAppStore((s) => s.pushToast);

  const [devices, setDevices] = useState<DeviceView[]>([]);
  const [loading, setLoading] = useState(false);

  const [currentPassword, setCurrentPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [confirmPassword, setConfirmPassword] = useState("");
  const [updatingPw, setUpdatingPw] = useState(false);

  const [showWipeModal, setShowWipeModal] = useState(false);
  const [wipeLocalFiles, setWipeLocalFiles] = useState(true);
  const [wiping, setWiping] = useState(false);

  const loadDevices = useCallback(async () => {
    setLoading(true);
    try {
      const list = await api.listDevices();
      setDevices(list);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setLoading(false);
    }
  }, [pushToast]);

  useEffect(() => {
    loadDevices();
  }, [loadDevices]);

  async function handleRevoke(d: DeviceView) {
    if (
      !confirm(
        `确定要远程吊销设备「${d.device_name}」吗？该设备上的 Token 将立即失效。`,
      )
    ) {
      return;
    }
    try {
      await api.revokeDevice(d.device_id);
      pushToast("info", `已吊销设备 ${d.device_name}`);
      if (d.is_current) {
        await refreshAll();
      } else {
        await loadDevices();
      }
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  async function handleChangePassword(e: React.FormEvent) {
    e.preventDefault();
    if (newPassword.length < 8) {
      pushToast("error", "新主密码长度至少 8 位");
      return;
    }
    if (newPassword !== confirmPassword) {
      pushToast("error", "两次输入的新主密码不一致");
      return;
    }
    setUpdatingPw(true);
    try {
      await api.changeMasterPassword(currentPassword, newPassword);
      setCurrentPassword("");
      setNewPassword("");
      setConfirmPassword("");
      pushToast("success", "主密码已更新（所有加密数据无需重传）");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setUpdatingPw(false);
    }
  }

  async function handleSecureWipe() {
    setWiping(true);
    try {
      await api.secureWipeDevice(wipeLocalFiles);
      setShowWipeModal(false);
      await refreshAll();
      pushToast("info", "本机凭据与托管环境已安全擦除");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setWiping(false);
    }
  }

  return (
    <div className="h-full overflow-y-auto bg-slate-950 p-6">
      <div className="mx-auto max-w-4xl space-y-6">
        {/* Devices section */}
        <section className="rounded-2xl border border-slate-800 bg-slate-900/70 p-5">
          <div className="mb-4 flex items-center justify-between">
            <div>
              <h2 className="text-base font-semibold text-white">
                已授权设备列表
              </h2>
              <p className="text-xs text-slate-400">
                可查看每台设备的活跃状态；设备丢失或离职归还公司电脑前可一键远程吊销
              </p>
            </div>
            <button
              type="button"
              onClick={loadDevices}
              disabled={loading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
              />
              刷新
            </button>
          </div>

          <div className="space-y-2">
            {devices.map((d) => (
              <div
                key={d.device_id}
                className="flex items-center justify-between rounded-xl border border-slate-800 bg-slate-950 px-4 py-3"
              >
                <div className="flex items-center gap-3">
                  <Laptop className="h-5 w-5 text-indigo-400" />
                  <div>
                    <div className="flex items-center gap-2 text-sm font-medium text-white">
                      <span>{d.device_name}</span>
                      {d.is_current && (
                        <span className="rounded bg-indigo-500/20 px-1.5 py-0.5 text-[10px] text-indigo-300">
                          当前设备
                        </span>
                      )}
                      {d.revoked_at ? (
                        <span className="rounded bg-rose-500/20 px-1.5 py-0.5 text-[10px] text-rose-300">
                          已吊销
                        </span>
                      ) : (
                        <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] text-emerald-300">
                          活跃
                        </span>
                      )}
                    </div>
                    <div className="mt-0.5 text-xs text-slate-500">
                      {d.platform} ({d.os_version}) · 最近同步{" "}
                      {new Date(d.last_seen_at).toLocaleString()}
                    </div>
                  </div>
                </div>

                {!d.revoked_at && (
                  <button
                    type="button"
                    onClick={() => handleRevoke(d)}
                    className="rounded-lg border border-rose-500/30 bg-rose-500/10 px-3 py-1.5 text-xs text-rose-300 hover:bg-rose-500/20"
                  >
                    远程吊销
                  </button>
                )}
              </div>
            ))}
          </div>
        </section>

        {/* Change Master Password */}
        <section className="rounded-2xl border border-slate-800 bg-slate-900/70 p-5">
          <div className="mb-4 flex items-center gap-2">
            <KeyRound className="h-5 w-5 text-indigo-400" />
            <div>
              <h2 className="text-base font-semibold text-white">修改主密码</h2>
              <p className="text-xs text-slate-400">
                通过信封密钥重新包装 VaultKey，无需重新加密云端历史数据
              </p>
            </div>
          </div>

          <form
            onSubmit={handleChangePassword}
            className="grid grid-cols-1 gap-3 sm:grid-cols-3"
          >
            <input
              type="password"
              required
              value={currentPassword}
              onChange={(e) => setCurrentPassword(e.target.value)}
              placeholder="当前主密码"
              className="rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100 outline-none focus:border-indigo-500"
            />
            <input
              type="password"
              required
              value={newPassword}
              onChange={(e) => setNewPassword(e.target.value)}
              placeholder="新主密码（至少 8 位）"
              className="rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100 outline-none focus:border-indigo-500"
            />
            <input
              type="password"
              required
              value={confirmPassword}
              onChange={(e) => setConfirmPassword(e.target.value)}
              placeholder="确认新主密码"
              className="rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100 outline-none focus:border-indigo-500"
            />
            <div className="sm:col-span-3 flex justify-end">
              <button
                type="submit"
                disabled={updatingPw}
                className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
              >
                {updatingPw ? "更新中..." : "更新主密码"}
              </button>
            </div>
          </form>
        </section>

        {/* Danger Zone: Offboarding / Secure Wipe */}
        <section className="rounded-2xl border border-rose-500/30 bg-rose-950/15 p-5">
          <div className="flex items-center justify-between gap-4">
            <div className="flex items-start gap-3">
              <ShieldAlert className="mt-0.5 h-5 w-5 text-rose-400" />
              <div>
                <h2 className="text-base font-semibold text-rose-200">
                  离职 / 归还设备安全清理
                </h2>
                <p className="mt-1 text-xs text-rose-300/80">
                  一键远程吊销当前设备 Token、清除系统钥匙串缓存、卸载本机全局环境变量注入，并可选择性删除本地托管的 .env 与敏感文件。云端和其他设备的数据不受影响。
                </p>
              </div>
            </div>
            <button
              type="button"
              onClick={() => setShowWipeModal(true)}
              className="inline-flex shrink-0 items-center gap-1.5 rounded-xl bg-rose-600 px-4 py-2 text-xs font-medium text-white hover:bg-rose-500"
            >
              <Trash2 className="h-3.5 w-3.5" /> 安全擦除本机
            </button>
          </div>
        </section>
      </div>

      {showWipeModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
          <div className="w-full max-w-md rounded-2xl border border-rose-500/40 bg-slate-900 p-6 shadow-2xl">
            <h3 className="text-base font-semibold text-white">
              确认执行本机安全擦除？
            </h3>
            <p className="mt-2 text-xs leading-relaxed text-slate-300">
              此操作将吊销当前设备访问权限、清空本地 SQLite 缓存、清除钥匙串密钥，并移除本机 Shell/注册表注入。
            </p>
            <label className="mt-4 flex cursor-pointer items-center gap-2 text-xs text-slate-200">
              <input
                type="checkbox"
                checked={wipeLocalFiles}
                onChange={(e) => setWipeLocalFiles(e.target.checked)}
                className="rounded border-slate-600 bg-slate-800"
              />
              同时删除本机各项目目录下由 Envo 托管的 .env 与敏感配置文件
            </label>
            <div className="mt-6 flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setShowWipeModal(false)}
                className="rounded-xl border border-slate-700 bg-slate-800 px-4 py-2 text-xs text-slate-200"
              >
                取消
              </button>
              <button
                type="button"
                disabled={wiping}
                onClick={handleSecureWipe}
                className="rounded-xl bg-rose-600 px-4 py-2 text-xs font-medium text-white hover:bg-rose-500"
              >
                {wiping ? "擦除中..." : "确认擦除"}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
