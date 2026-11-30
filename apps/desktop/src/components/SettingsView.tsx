import { useEffect, useState } from "react";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { Save } from "lucide-react";
import { api } from "../lib/api";
import type { AppConfig } from "../lib/types";
import { useAppStore } from "../store/useAppStore";

export function SettingsView() {
  const appState = useAppStore((s) => s.appState);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const pushToast = useAppStore((s) => s.pushToast);

  const [draft, setDraft] = useState<AppConfig | null>(
    appState?.config ?? null,
  );
  const [globsText, setGlobsText] = useState(
    appState?.config.custom_globs.join(", ") ?? "",
  );
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (appState?.config) {
      setDraft(appState.config);
      setGlobsText(appState.config.custom_globs.join(", "));
      isEnabled()
        .then((enabled) => {
          setDraft((prev) => (prev ? { ...prev, autostart: enabled } : prev));
        })
        .catch(() => {});
    }
  }, [appState]);

  if (!draft) return null;

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    if (!draft) return;
    setSaving(true);
    try {
      const nextConfig: AppConfig = {
        ...draft,
        custom_globs: globsText
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      };
      try {
        if (nextConfig.autostart) {
          await enable();
        } else {
          await disable();
        }
      } catch {
        // Autostart plugin may be unavailable in dev/sandboxed tests
      }
      await api.updateSettings(nextConfig);
      await refreshAll();
      pushToast("success", "设置已保存");
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="h-full overflow-y-auto bg-slate-950 p-6">
      <form
        onSubmit={handleSave}
        className="mx-auto max-w-2xl space-y-5 rounded-2xl border border-slate-800 bg-slate-900/70 p-6"
      >
        <div>
          <h1 className="text-lg font-semibold text-white">客户端偏好设置</h1>
          <p className="text-xs text-slate-400">
            同步频率、系统自启、全局文件自动发现规则与服务端连接信息
          </p>
        </div>

        <div className="space-y-4 text-xs">
          <div>
            <label className="mb-1 block text-slate-300">同步服务端 URL</label>
            <input
              type="text"
              disabled
              value={draft.server_url ?? ""}
              className="w-full rounded-xl border border-slate-800 bg-slate-950 px-3 py-2 font-mono text-slate-400"
            />
          </div>

          <div>
            <label className="mb-1 block text-slate-300">本机设备名称</label>
            <input
              type="text"
              value={draft.device_name}
              onChange={(e) =>
                setDraft({ ...draft, device_name: e.target.value })
              }
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-slate-100 outline-none focus:border-indigo-500"
            />
          </div>

          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="mb-1 block text-slate-300">
                后台增量轮询间隔（秒）
              </label>
              <input
                type="number"
                min={10}
                max={3600}
                value={draft.poll_interval_secs}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    poll_interval_secs: Number(e.target.value) || 30,
                  })
                }
                className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-slate-100 outline-none focus:border-indigo-500"
              />
            </div>

            <div>
              <label className="mb-1 block text-slate-300">
                单文件体积上限（MB）
              </label>
              <input
                type="number"
                min={1}
                max={50}
                value={Math.round(draft.max_file_bytes / (1024 * 1024))}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    max_file_bytes:
                      Math.max(1, Number(e.target.value) || 10) * 1024 * 1024,
                  })
                }
                className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 text-slate-100 outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          <div>
            <label className="mb-1 block text-slate-300">
              全局自动纳管敏感文件 Glob 规则（逗号分隔，自动排除 Git 已追踪文件）
            </label>
            <input
              type="text"
              value={globsText}
              onChange={(e) => setGlobsText(e.target.value)}
              className="w-full rounded-xl border border-slate-700 bg-slate-950 px-3 py-2 font-mono text-slate-100 outline-none focus:border-indigo-500"
            />
          </div>

          <div className="space-y-2.5 pt-2">
            <label className="flex cursor-pointer items-center gap-2 text-slate-200">
              <input
                type="checkbox"
                checked={draft.enable_launchctl}
                onChange={(e) =>
                  setDraft({ ...draft, enable_launchctl: e.target.checked })
                }
                className="rounded border-slate-600 bg-slate-800"
              />
              macOS 同步全局环境变量到 launchctl setenv（使 Dock 启动的 IDE 直接生效）
            </label>

            <label className="flex cursor-pointer items-center gap-2 text-slate-200">
              <input
                type="checkbox"
                checked={draft.autostart}
                onChange={(e) =>
                  setDraft({ ...draft, autostart: e.target.checked })
                }
                className="rounded border-slate-600 bg-slate-800"
              />
              开机自动启动并在后台系统托盘运行
            </label>
          </div>
        </div>

        <div className="flex justify-end pt-2">
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "保存中..." : "保存设置"}
          </button>
        </div>
      </form>
    </div>
  );
}
