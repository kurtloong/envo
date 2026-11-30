import { useState } from "react";
import { KeyRound } from "lucide-react";
import { VaultLayout } from "./VaultLayout";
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
    <VaultLayout
      title="解锁保险库"
      description={`${appState?.config.device_name ?? ""} · ${appState?.config.server_url ?? ""}`}
    >
      <form onSubmit={handleUnlock} className="space-y-4">
        <label htmlFor="unlock-password" className="block text-sm font-medium">
          主密码
        </label>
        <div className="relative">
          <KeyRound className="pointer-events-none absolute left-3 top-2.5 h-4 w-4 text-muted" />
          <input
            id="unlock-password"
            autoComplete="current-password"
            type="password"
            required
            autoFocus
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            placeholder="输入主密码解锁"
            className="w-full rounded-md border border-line bg-surface py-2.5 pl-9 pr-3 text-sm text-ink outline-none focus:border-strong"
          />
        </div>
        <button
          type="submit"
          disabled={unlocking}
          className="w-full rounded-md bg-ink py-2.5 text-sm font-medium text-white hover:bg-strong disabled:opacity-50"
        >
          {unlocking ? "正在解锁..." : "解锁并同步"}
        </button>
      </form>
    </VaultLayout>
  );
}
