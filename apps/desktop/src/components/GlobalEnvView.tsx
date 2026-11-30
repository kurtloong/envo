import { useCallback, useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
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
      !(await window.confirm(
        "确定要清理本机的 Envo 全局环境变量注入（移除 ~/.zshrc 引用 / ~/.envo/env.sh 或 Windows 注册表托管键）吗？云端数据不会被删除。",
      ))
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
    <div className="h-full overflow-y-auto py-2">
      <StructuredEnvEditor
        title="全局环境变量"
        subtitle="这些变量供本机多个项目共享，并同步到其他设备。"
        deviceId={deviceId}
        payload={payload}
        saving={saving}
        onSave={handleSave}
      />
      <details className="mx-7 mt-6 border-t border-line py-4">
        <summary className="text-sm font-medium">本机写入方式</summary>
        <p className="mt-3 max-w-2xl text-xs leading-6 text-muted">
          macOS 写入 <code>~/.envo/env.sh</code>（0600），由{" "}
          <code>~/.zshrc</code> 加载
          {appState?.config.enable_launchctl ? "，并同步到 launchctl" : ""}
          。Windows 写入 <code>HKCU\Environment</code>。PATH 等系统变量受保护。
        </p>
        <button
          type="button"
          onClick={handleUninstall}
          className="action mt-3 text-danger"
        >
          <Trash2 size={14} />
          清理本机注入
        </button>
      </details>
    </div>
  );
}
