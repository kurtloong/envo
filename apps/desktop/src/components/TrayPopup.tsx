import { useEffect, useState } from "react";
import { ArrowUpRight, LockKeyhole, RefreshCw, X } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "../lib/api";
import type { AppStateView } from "../lib/types";
import { Wordmark } from "./Wordmark";

const labels = {
  unlocked: "已解锁",
  locked: "已锁定",
  revoked: "设备已吊销",
  uninitialized: "待配置",
};

export function TrayPopup() {
  const [state, setState] = useState<AppStateView | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const hide = () => getCurrentWindow().hide();

  useEffect(() => {
    let current = true;
    let latest = 0;
    const refresh = async () => {
      const id = ++latest;
      try {
        const next = await api.getAppState();
        if (current && latest === id) setState(next);
      } catch (e) {
        if (current && latest === id) setMessage(String(e));
      }
    };
    const onFocus = () => {
      setMessage("");
      void refresh();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void hide();
    };
    window.addEventListener("focus", onFocus);
    window.addEventListener("keydown", onKey);
    if (document.hasFocus()) void refresh();
    const stop = api.onEngineEvent((event) => {
      if (document.hasFocus() && event.type !== "sync_started") void refresh();
    });
    return () => {
      current = false;
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("keydown", onKey);
      void stop.then((fn) => fn()).catch(() => {});
    };
  }, []);

  async function act(action: "sync" | "lock" | "open") {
    setBusy(true);
    setMessage("");
    try {
      if (action === "open") {
        await invoke("open_workspace");
        await hide();
        return;
      }
      if (action === "lock") await api.lockVault();
      else {
        const report = await api.syncNow();
        setMessage(
          `同步完成 · 拉取 ${report.pulled_items} 项，推送 ${report.pushed_items} 项`,
        );
      }
      setState(await api.getAppState());
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  }

  const unlocked = state?.lock_state === "unlocked";
  return (
    <main className="tray-panel flex flex-col overflow-auto border border-line bg-surface p-4">
      <header className="flex items-center justify-between">
        <Wordmark />
        <button
          type="button"
          className="rounded p-1 hover:bg-wash"
          aria-label="关闭面板"
          onClick={hide}
        >
          <X size={16} />
        </button>
      </header>
      <section className="my-3 border-y border-line py-3">
        <div className="flex items-center justify-between gap-2 text-sm">
          <strong className="truncate">
            {state?.config.device_name || "本机保险库"}
          </strong>
          <span className="shrink-0">
            {state ? labels[state.lock_state] : "正在读取…"}
          </span>
        </div>
        {unlocked && (
          <p className="mt-1 text-xs text-muted">
            {state.project_count} 个项目 · {state.conflict_count} 个冲突 ·{" "}
            {state.last_synced_at
              ? `上次同步 ${new Date(state.last_synced_at).toLocaleTimeString()}`
              : "尚无同步记录"}
          </p>
        )}
      </section>
      {unlocked && (
        <div className="flex gap-2">
          <button
            className="action flex-1"
            disabled={busy}
            onClick={() => act("sync")}
          >
            <RefreshCw size={14} />
            立即同步
          </button>
          <button
            className="action flex-1"
            disabled={busy}
            onClick={() => act("lock")}
          >
            <LockKeyhole size={14} />
            锁定保险库
          </button>
        </div>
      )}
      <p
        role="status"
        className="my-2 max-h-12 overflow-auto break-words text-xs text-body"
      >
        {message}
      </p>
      <button
        className="action primary mt-auto"
        disabled={busy}
        onClick={() => act("open")}
      >
        {state?.lock_state === "locked" ? "打开 Envo 解锁" : "打开 Envo"}
        <ArrowUpRight size={14} />
      </button>
    </main>
  );
}
