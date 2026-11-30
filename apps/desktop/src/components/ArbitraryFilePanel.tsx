import { useEffect, useState } from "react";
import { FileCode2, History, Lock, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import type {
  FilePreviewView,
  ItemSummaryView,
  PlatformScope,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

interface ArbitraryFilePanelProps {
  item: ItemSummaryView;
  onUpdated: () => Promise<void>;
  onOpenHistory: () => void;
}

export function ArbitraryFilePanel({
  item,
  onUpdated,
  onOpenHistory,
}: ArbitraryFilePanelProps) {
  const pushToast = useAppStore((s) => s.pushToast);
  const [preview, setPreview] = useState<FilePreviewView | null>(null);
  const [platformScope, setPlatformScope] = useState<PlatformScope>(
    item.platform_scope,
  );
  const [disabledHere, setDisabledHere] = useState(
    item.disabled_for_current_device,
  );
  const [restrictPerms, setRestrictPerms] = useState(
    (item.file_mode & 0o077) === 0,
  );
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setPlatformScope(item.platform_scope);
    setDisabledHere(item.disabled_for_current_device);
    setRestrictPerms((item.file_mode & 0o077) === 0);
    api
      .getFilePreview(item.item_id)
      .then(setPreview)
      .catch(() => setPreview(null));
  }, [item]);

  async function handleSaveRules() {
    setSaving(true);
    try {
      await api.updateItemRules(
        item.item_id,
        platformScope,
        disabledHere,
        restrictPerms ? 0o600 : 0o644,
      );
      pushToast("success", "文件同步策略已更新");
      await onUpdated();
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setSaving(false);
    }
  }

  async function handleRemove() {
    if (
      !(await window.confirm(
        `确认从 Envo 移除敏感文件 ${item.rel_path} 的同步吗？（不会删除本地磁盘文件）`,
      ))
    ) {
      return;
    }
    try {
      await api.removeItem(item.item_id);
      pushToast("info", `已停止同步 ${item.rel_path}`);
      await onUpdated();
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  return (
    <div className="flex h-full flex-col">
      <div className="flex items-center justify-between border-b border-line px-5 py-4">
        <div className="flex items-center gap-2.5">
          <FileCode2 className="h-5 w-5 text-ink" />
          <div>
            <h2 className="font-mono text-sm font-semibold text-ink">
              {item.rel_path}
            </h2>
            <p className="text-xs text-muted">
              版本 Rev #{item.current_rev} ·{" "}
              {preview
                ? `${(preview.size_bytes / 1024).toFixed(2)} KB · SHA256 ${preview.sha256.slice(0, 12)}...`
                : "加载中..."}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onOpenHistory}
            className="inline-flex items-center gap-1.5 rounded-lg border border-line bg-wash px-2.5 py-1.5 text-xs text-body hover:bg-selected"
          >
            <History className="h-3.5 w-3.5" /> 历史版本
          </button>
          <button
            type="button"
            onClick={handleRemove}
            className="inline-flex items-center gap-1.5 rounded-lg border border-danger-line bg-danger-wash px-2.5 py-1.5 text-xs text-danger hover:bg-danger-wash"
          >
            <Trash2 className="h-3.5 w-3.5" /> 移除同步
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-4 border-b border-line bg-canvas px-5 py-3 text-xs">
        <label className="flex items-center gap-2 text-body">
          <span>平台作用域：</span>
          <select
            value={platformScope}
            onChange={(e) => setPlatformScope(e.target.value as PlatformScope)}
            className="rounded-lg border border-line bg-surface px-2 py-1 text-xs text-ink"
          >
            <option value="all">全平台</option>
            <option value="macos">仅 macOS</option>
            <option value="windows">仅 Windows</option>
          </select>
        </label>

        <label className="flex cursor-pointer items-center gap-1.5 text-body">
          <input
            type="checkbox"
            checked={restrictPerms}
            onChange={(e) => setRestrictPerms(e.target.checked)}
            className="rounded border-line bg-wash"
          />
          <Lock className="h-3.5 w-3.5 text-success" />
          限制本地文件权限为 0600
        </label>

        <label className="flex cursor-pointer items-center gap-1.5 text-body">
          <input
            type="checkbox"
            checked={disabledHere}
            onChange={(e) => setDisabledHere(e.target.checked)}
            className="rounded border-line bg-wash"
          />
          本机忽略此文件
        </label>

        <button
          type="button"
          disabled={saving}
          onClick={handleSaveRules}
          className="ml-auto rounded-lg bg-ink px-3 py-1.5 font-medium text-white hover:bg-strong disabled:opacity-50"
        >
          {saving ? "保存中..." : "应用规则"}
        </button>
      </div>

      <div className="flex-1 overflow-auto p-5">
        {preview?.is_text && preview.text_preview !== null ? (
          <pre className="rounded-md border border-line bg-surface p-4 font-mono text-xs leading-relaxed text-body">
            {preview.text_preview}
          </pre>
        ) : (
          <div className="rounded-md border border-dashed border-line py-14 text-center text-xs text-muted">
            二进制文件或证书（共 {preview?.size_bytes ?? 0} 字节），已通过
            AES-256-GCM 端到端加密同步
          </div>
        )}
      </div>
    </div>
  );
}
