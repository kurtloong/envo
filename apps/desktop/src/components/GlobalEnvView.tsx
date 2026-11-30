import { useCallback, useEffect, useState } from "react";
import { Terminal, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import type { StructuredEnvPayload } from "../lib/types";
import { useAppStore } from "../store/useAppStore";
import { StructuredEnvEditor } from "./StructuredEnvEditor";

export function GlobalEnvView() {
  const appState = useAppStore((s) => s.appState);
  const pushToast = useAppStore((s) => s.pushToast);
  const refreshProjectsAndConflicts = useAppStore(
    (s) => s.refreshProjectsAndConflicts,
  );
  const [payload, setPayload] = useState<StructuredEnvPayload>({
    schema_version: 1,
    entries: [],
  });
  const [saving, setSaving] = useState(false);

  const load = useCallback(async () => {
    try {
      const data = await api.getGlobalEnvPayload();
      setPayload(data);
    } catch (err) {
      pushToast("error", String(err));
    }
  }, [pushToast]);

  useEffect(() => {
    load();
  }, [load]);

  async function handleSave(next: StructuredEnvPayload) {
    setSaving(true);
    try {
      const report = await api.saveGlobalEnvPayload(next);
      setPayload(next);
      await refreshProjectsAndConflicts();
      pushToast(
        "success",
        `已应用 ${report.applied_keys} 个全局环境变量并同步${report.launchctl_synced ? "（含 launchctl GUI 注入）" : ""}`,
      );
    } catch (err) {
      pushToast("error", `保存失败：${String(err)}`);
    } finally {
      setSaving(false);
    }
  }

  async function handleUninstall() {
    if (
      !confirm(
        "确定要清理本机的 Envo 全局环境变量注入（移除 ~/.zshrc 引用 / ~/.envo/env.sh 或 Windows 注册表托管键）吗？云端数据不会被删除。",
      )
    ) {
      return;
    }
    try {
      await api.uninstallGlobalEnv();
      pushToast("info", "已干净卸载本机全局环境变量托管");
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  const deviceId = appState?.config.device_id ?? "";

  return (
    <div className="flex h-full flex-col bg-slate-950">
      <div className="flex items-center justify-between gap-4 border-b border-slate-800 bg-indigo-500/5 px-5 py-3 text-xs text-slate-300">
        <div className="flex items-center gap-2.5">
          <Terminal className="h-4 w-4 text-indigo-400" />
          <span>
            <strong>跨平台原生托管：</strong>
            macOS 写入 <code className="text-indigo-300">~/.envo/env.sh</code>（0600）并挂载至{" "}
            <code className="text-indigo-300">~/.zshrc</code>
            {appState?.config.enable_launchctl ? " + launchctl setenv" : ""}；Windows 写入{" "}
            <code className="text-indigo-300">HKCU\Environment</code>。系统关键变量（如 PATH）受保护禁止覆写。
          </span>
        </div>
        <button
          type="button"
          onClick={handleUninstall}
          className="inline-flex shrink-0 items-center gap-1 rounded-lg border border-rose-500/30 bg-rose-500/10 px-2.5 py-1.5 text-rose-300 hover:bg-rose-500/20"
        >
          <Trash2 className="h-3.5 w-3.5" /> 清理本机注入
        </button>
      </div>

      <div className="min-h-0 flex-1">
        <StructuredEnvEditor
          title="系统 / Shell 全局环境变量"
          subtitle="适用于多项目共享的 API Token、云厂商凭证、代理设置等"
          deviceId={deviceId}
          payload={payload}
          saving={saving}
          onSave={handleSave}
        />
      </div>
    </div>
  );
}
