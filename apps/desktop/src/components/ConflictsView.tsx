import { useState } from "react";
import { AlertTriangle, CheckCircle2, FileWarning } from "lucide-react";
import { api } from "../lib/api";
import type {
  ConflictView,
  FileConflictStrategy,
  KeyChoice,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";

export function ConflictsView() {
  const conflicts = useAppStore((s) => s.conflicts);
  const refreshProjectsAndConflicts = useAppStore(
    (s) => s.refreshProjectsAndConflicts,
  );
  const pushToast = useAppStore((s) => s.pushToast);

  const [choices, setChoices] = useState<Record<string, Record<string, KeyChoice>>>({});
  const [customValues, setCustomValues] = useState<Record<string, Record<string, string>>>({});
  const [resolvingId, setResolvingId] = useState<string | null>(null);

  async function handleResolveDotenv(c: ConflictView) {
    if (c.conflict.kind !== "dotenv") return;
    setResolvingId(c.item_id);
    try {
      const itemChoices = choices[c.item_id] ?? {};
      const itemCustoms = customValues[c.item_id] ?? {};
      const resolutions = c.conflict.conflicts.map((kc) => {
        const picked = itemChoices[kc.key] ?? "local";
        if (
          typeof picked === "object" &&
          "custom" in picked
        ) {
          return {
            key: kc.key,
            choice: { custom: { value: itemCustoms[kc.key] ?? "" } },
          };
        }
        return { key: kc.key, choice: picked };
      });
      await api.resolveDotenvConflict(c.item_id, resolutions);
      await refreshProjectsAndConflicts();
      pushToast("success", `${c.rel_path} 冲突已解决并同步`);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setResolvingId(null);
    }
  }

  async function handleResolveFile(
    c: ConflictView,
    strategy: FileConflictStrategy,
  ) {
    setResolvingId(c.item_id);
    try {
      await api.resolveFileConflict(c.item_id, strategy);
      await refreshProjectsAndConflicts();
      pushToast("success", `${c.rel_path} 文件冲突已处理`);
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setResolvingId(null);
    }
  }

  if (conflicts.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center bg-slate-950 text-center">
        <CheckCircle2 className="mb-3 h-10 w-10 text-emerald-400" />
        <h2 className="text-base font-semibold text-white">当前没有任何冲突</h2>
        <p className="mt-1 text-xs text-slate-400">
          所有不同 Key 的并发修改已在后台自动三方合并
        </p>
      </div>
    );
  }

  return (
    <div className="h-full overflow-y-auto bg-slate-950 p-6">
      <div className="mx-auto max-w-4xl space-y-6">
        <div>
          <h1 className="text-lg font-semibold text-white">
            同步冲突中心 ({conflicts.length})
          </h1>
          <p className="text-xs text-slate-400">
            同一 Key 或非 .env 二进制/文本文件在多台设备同时被修改，请选择保留策略
          </p>
        </div>

        {conflicts.map((c) => (
          <div
            key={c.item_id}
            className="rounded-2xl border border-amber-500/30 bg-slate-900 p-5"
          >
            <div className="mb-4 flex items-center justify-between">
              <div className="flex items-center gap-2.5">
                <AlertTriangle className="h-5 w-5 text-amber-400" />
                <div>
                  <h3 className="font-mono text-sm font-semibold text-white">
                    {c.project_name ? `${c.project_name} / ` : ""}
                    {c.rel_path}
                  </h3>
                  <p className="text-xs text-slate-400">
                    远端最新版本 Rev #{c.conflict.remote_rev}
                  </p>
                </div>
              </div>
            </div>

            {c.conflict.kind === "dotenv" ? (
              <div className="space-y-3">
                {c.conflict.conflicts.map((kc) => {
                  const currentChoice =
                    choices[c.item_id]?.[kc.key] ?? "local";
                  const isCustom =
                    typeof currentChoice === "object" &&
                    "custom" in currentChoice;

                  return (
                    <div
                      key={kc.key}
                      className="rounded-xl border border-slate-800 bg-slate-950 p-3.5"
                    >
                      <div className="mb-2 font-mono text-xs font-semibold text-indigo-300">
                        {kc.key}
                      </div>

                      <div className="grid grid-cols-3 gap-2 text-xs">
                        <div className="rounded-lg border border-slate-800 bg-slate-900/60 p-2">
                          <div className="mb-1 text-[10px] text-slate-500">
                            共同基线 (Base)
                          </div>
                          <code className="break-all font-mono text-slate-400">
                            {kc.base?.base_value ?? "<无>"}
                          </code>
                        </div>

                        <button
                          type="button"
                          onClick={() =>
                            setChoices((prev) => ({
                              ...prev,
                              [c.item_id]: {
                                ...prev[c.item_id],
                                [kc.key]: "local",
                              },
                            }))
                          }
                          className={`rounded-lg border p-2 text-left transition ${
                            currentChoice === "local"
                              ? "border-indigo-500 bg-indigo-500/15"
                              : "border-slate-800 bg-slate-900/60 hover:border-slate-700"
                          }`}
                        >
                          <div className="mb-1 text-[10px] text-indigo-300">
                            本机修改 (Local)
                          </div>
                          <code className="break-all font-mono text-slate-100">
                            {kc.local ? kc.local.base_value : "<已删除>"}
                          </code>
                        </button>

                        <button
                          type="button"
                          onClick={() =>
                            setChoices((prev) => ({
                              ...prev,
                              [c.item_id]: {
                                ...prev[c.item_id],
                                [kc.key]: "remote",
                              },
                            }))
                          }
                          className={`rounded-lg border p-2 text-left transition ${
                            currentChoice === "remote"
                              ? "border-emerald-500 bg-emerald-500/15"
                              : "border-slate-800 bg-slate-900/60 hover:border-slate-700"
                          }`}
                        >
                          <div className="mb-1 text-[10px] text-emerald-300">
                            远端版本 (Remote)
                          </div>
                          <code className="break-all font-mono text-slate-100">
                            {kc.remote ? kc.remote.base_value : "<已删除>"}
                          </code>
                        </button>
                      </div>

                      <div className="mt-2 flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() =>
                            setChoices((prev) => ({
                              ...prev,
                              [c.item_id]: {
                                ...prev[c.item_id],
                                [kc.key]: { custom: { value: "" } },
                              },
                            }))
                          }
                          className={`rounded-lg px-2 py-1 text-[11px] ${
                            isCustom
                              ? "bg-amber-500/20 text-amber-300"
                              : "bg-slate-800 text-slate-400 hover:text-slate-200"
                          }`}
                        >
                          自定义值
                        </button>
                        {isCustom && (
                          <input
                            type="text"
                            value={customValues[c.item_id]?.[kc.key] ?? ""}
                            onChange={(e) =>
                              setCustomValues((prev) => ({
                                ...prev,
                                [c.item_id]: {
                                  ...prev[c.item_id],
                                  [kc.key]: e.target.value,
                                },
                              }))
                            }
                            placeholder="输入合并后的最终值..."
                            className="flex-1 rounded-lg border border-slate-700 bg-slate-900 px-2.5 py-1 font-mono text-xs text-slate-100"
                          />
                        )}
                      </div>
                    </div>
                  );
                })}

                <div className="flex justify-end pt-2">
                  <button
                    type="button"
                    disabled={resolvingId === c.item_id}
                    onClick={() => handleResolveDotenv(c)}
                    className="rounded-xl bg-indigo-600 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-500 disabled:opacity-50"
                  >
                    {resolvingId === c.item_id
                      ? "提交中..."
                      : "应用选择并推送新版本"}
                  </button>
                </div>
              </div>
            ) : (
              <div className="space-y-4">
                <div className="flex items-center gap-3 rounded-xl border border-slate-800 bg-slate-950 p-3 text-xs text-slate-300">
                  <FileWarning className="h-5 w-5 text-amber-400" />
                  <div className="space-y-1 font-mono">
                    <div>
                      本机 SHA256: {c.conflict.local_payload.sha256.slice(0, 20)}...
                    </div>
                    <div>
                      远端 SHA256: {c.conflict.remote_payload.sha256.slice(0, 20)}...
                    </div>
                  </div>
                </div>
                <div className="flex flex-wrap gap-2">
                  <button
                    type="button"
                    disabled={resolvingId === c.item_id}
                    onClick={() =>
                      handleResolveFile(c, "use_remote_with_backup")
                    }
                    className="rounded-xl bg-emerald-600 px-3.5 py-2 text-xs font-medium text-white hover:bg-emerald-500"
                  >
                    使用远端（本机保存 .bak 备份）
                  </button>
                  <button
                    type="button"
                    disabled={resolvingId === c.item_id}
                    onClick={() => handleResolveFile(c, "keep_local")}
                    className="rounded-xl bg-indigo-600 px-3.5 py-2 text-xs font-medium text-white hover:bg-indigo-500"
                  >
                    保留本机覆盖远端
                  </button>
                  <button
                    type="button"
                    disabled={resolvingId === c.item_id}
                    onClick={() => handleResolveFile(c, "save_copy")}
                    className="rounded-xl border border-slate-700 bg-slate-800 px-3.5 py-2 text-xs font-medium text-slate-200 hover:bg-slate-700"
                  >
                    保留本机并另存远端副本 (.remote-copy)
                  </button>
                </div>
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
