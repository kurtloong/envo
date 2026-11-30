import { useState } from "react";
import { KeyRound, Lock } from "lucide-react";
import { api } from "../lib/api";
import { useAppStore } from "../store/useAppStore";

export function LockScreenView() {
  const appState = useAppStore((s) => s.appState);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const pushToast = useAppStore((s) => s.pushToast);

  const [password, setPassword] = useState("");
  const [unlocking, setUnlocking] = useState(false);

  async function handleUnlock(e: React.FormEvent) {
    e.preventDefault();
    setUnlocking(true);
    try {
      await api.unlockWithPassword(password);
      setPassword("");
      await refreshAll();
    } catch (err) {
      pushToast("error", `解锁失败：${String(err)}`);
    } finally {
      setUnlocking(false);
    }
  }

  return (
    <div className="flex min-h-screen items-center justify-center bg-slate-950 p-6">
      <div className="w-full max-w-md rounded-2xl border border-slate-800 bg-slate-900 p-7 shadow-2xl">
        <div className="mb-6 flex flex-col items-center text-center">
          <div className="mb-3 rounded-2xl bg-indigo-500/15 p-3.5 text-indigo-400">
            <Lock className="h-7 w-7" />
          </div>
          <h1 className="text-lg font-semibold text-white">保险库已锁定</h1>
          <p className="mt-1 text-xs text-slate-400">
            设备：{appState?.config.device_name} ·{" "}
            {appState?.config.server_url}
          </p>
        </div>

        <form onSubmit={handleUnlock} className="space-y-4">
          <div className="relative">
            <KeyRound className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-slate-500" />
            <input
              type="password"
              required
              autoFocus
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="输入主密码解锁"
              className="w-full rounded-xl border border-slate-700 bg-slate-950 py-2.5 pl-9 pr-3 text-sm text-slate-100 outline-none focus:border-indigo-500"
            />
          </div>
          <button
            type="submit"
            disabled={unlocking}
            className="w-full rounded-xl bg-indigo-600 py-2.5 text-sm font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            {unlocking ? "正在解锁..." : "解锁并同步"}
          </button>
        </form>
      </div>
    </div>
  );
}
