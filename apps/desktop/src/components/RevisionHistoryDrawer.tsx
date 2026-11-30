import { useEffect, useState } from "react";
import { History, RotateCcw, X } from "lucide-react";
import { api } from "../lib/api";
import type { RevisionInfoView, RevisionPreview } from "../lib/types";
import { useAppStore } from "../store/useAppStore";

export function RevisionHistoryDrawer() {
  const historyItemId = useAppStore((s) => s.historyItemId);
  const historyItemLabel = useAppStore((s) => s.historyItemLabel);
  const closeHistory = useAppStore((s) => s.closeHistory);
  const refreshProjectsAndConflicts = useAppStore(
    (s) => s.refreshProjectsAndConflicts,
  );
  const pushToast = useAppStore((s) => s.pushToast);

  const [revisions, setRevisions] = useState<RevisionInfoView[]>([]);
  const [selectedRev, setSelectedRev] = useState<number | null>(null);
  const [preview, setPreview] = useState<RevisionPreview | null>(null);
  const [rollingBack, setRollingBack] = useState(false);

  useEffect(() => {
    if (!historyItemId) return;
    setRevisions([]);
    setSelectedRev(null);
    setPreview(null);
    api
      .listRevisions(historyItemId)
      .then((list) => {
        setRevisions(list);
        if (list[0]) setSelectedRev(list[0].rev);
      })
      .catch((err) => pushToast("error", String(err)));
  }, [historyItemId, pushToast]);

  useEffect(() => {
    if (!historyItemId || selectedRev === null) return;
    api
      .previewRevision(historyItemId, selectedRev)
      .then(setPreview)
      .catch((err) => pushToast("error", String(err)));
  }, [historyItemId, selectedRev, pushToast]);

  if (!historyItemId) return null;

  async function handleRollback(rev: number) {
    if (!historyItemId) return;
    if (!confirm(`确定将配置回滚到版本 Rev #${rev} 吗？这会生成一个新的递增版本并同步到所有设备。`)) {
      return;
    }
    setRollingBack(true);
    try {
      await api.rollbackRevision(historyItemId, rev);
      await refreshProjectsAndConflicts();
      pushToast("success", `已回滚到 Rev #${rev} 并同步`);
      closeHistory();
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setRollingBack(false);
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex justify-end bg-black/60 backdrop-blur-xs">
      <div className="flex h-full w-full max-w-2xl flex-col border-l border-slate-800 bg-slate-900 shadow-2xl">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-4">
          <div className="flex items-center gap-2.5">
            <History className="h-5 w-5 text-indigo-400" />
            <div>
              <h2 className="text-sm font-semibold text-white">
                历史版本快照
              </h2>
              <p className="font-mono text-xs text-slate-400">
                {historyItemLabel}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={closeHistory}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex min-h-0 flex-1">
          <div className="w-60 shrink-0 overflow-y-auto border-r border-slate-800 p-3">
            <div className="space-y-1.5">
              {revisions.map((r) => (
                <button
                  key={r.rev}
                  type="button"
                  onClick={() => setSelectedRev(r.rev)}
                  className={`w-full rounded-xl p-2.5 text-left text-xs transition ${
                    selectedRev === r.rev
                      ? "bg-indigo-600/20 text-white ring-1 ring-indigo-500/40"
                      : "bg-slate-950/60 text-slate-300 hover:bg-slate-800"
                  }`}
                >
                  <div className="flex items-center justify-between font-medium">
                    <span>Rev #{r.rev}</span>
                    <span className="text-[10px] text-slate-500">
                      {(r.size_bytes / 1024).toFixed(1)} KB
                    </span>
                  </div>
                  <div className="mt-1 truncate text-[11px] text-slate-400">
                    {r.updated_by_device_name ?? r.updated_by_device_id}
                  </div>
                  <div className="mt-0.5 text-[10px] text-slate-500">
                    {new Date(r.created_at).toLocaleString()}
                  </div>
                </button>
              ))}
            </div>
          </div>

          <div className="flex min-w-0 flex-1 flex-col bg-slate-950 p-4">
            {preview ? (
              <>
                <div className="mb-3 flex items-center justify-between">
                  <span className="text-xs font-medium text-slate-300">
                    版本内容预览 (Rev #{preview.rev})
                  </span>
                  <button
                    type="button"
                    disabled={rollingBack}
                    onClick={() => handleRollback(preview.rev)}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    {rollingBack ? "恢复中..." : "恢复此版本"}
                  </button>
                </div>

                <div className="flex-1 overflow-y-auto rounded-xl border border-slate-800 bg-slate-900/60 p-3">
                  {preview.kind === "dotenv" ? (
                    <div className="space-y-1.5 font-mono text-xs">
                      {preview.payload.entries.map((e) => (
                        <div
                          key={e.key}
                          className="flex gap-2 border-b border-slate-800/60 pb-1"
                        >
                          <span className="text-indigo-300">{e.key}=</span>
                          <span className="break-all text-slate-200">
                            {e.base_value}
                          </span>
                        </div>
                      ))}
                    </div>
                  ) : preview.is_text && preview.text_preview ? (
                    <pre className="whitespace-pre-wrap font-mono text-xs text-slate-200">
                      {preview.text_preview}
                    </pre>
                  ) : (
                    <div className="py-10 text-center text-xs text-slate-400">
                      二进制文件（{preview.size_bytes} 字节 · SHA256{" "}
                      {preview.sha256.slice(0, 12)}...）
                    </div>
                  )}
                </div>
              </>
            ) : (
              <div className="flex h-full items-center justify-center text-xs text-slate-500">
                请选择左侧版本查看快照
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
