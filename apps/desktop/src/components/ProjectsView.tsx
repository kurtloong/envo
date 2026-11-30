import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  FilePlus2,
  FolderGit2,
  FolderPlus,
  Plus,
  RefreshCw,
  Trash2,
} from "lucide-react";
import { api } from "../lib/api";
import type { ItemSummaryView, StructuredEnvPayload } from "../lib/types";
import { useAppStore } from "../store/useAppStore";
import { ArbitraryFilePanel } from "./ArbitraryFilePanel";
import { StructuredEnvEditor } from "./StructuredEnvEditor";

export function ProjectsView() {
  const appState = useAppStore((s) => s.appState);
  const projects = useAppStore((s) => s.projects);
  const selectedProjectId = useAppStore((s) => s.selectedProjectId);
  const setSelectedProjectId = useAppStore((s) => s.setSelectedProjectId);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const refreshProjectsAndConflicts = useAppStore(
    (s) => s.refreshProjectsAndConflicts,
  );
  const openHistory = useAppStore((s) => s.openHistory);
  const pushToast = useAppStore((s) => s.pushToast);

  const [items, setItems] = useState<ItemSummaryView[]>([]);
  const [selectedItemId, setSelectedItemId] = useState<string | null>(null);
  const [dotenvPayload, setDotenvPayload] =
    useState<StructuredEnvPayload | null>(null);
  const [savingEnv, setSavingEnv] = useState(false);
  const [scanning, setScanning] = useState(false);
  const [globsDraft, setGlobsDraft] = useState("");
  const [showGlobsEditor, setShowGlobsEditor] = useState(false);

  const activeProject =
    projects.find((p) => p.project.project_id === selectedProjectId) ?? null;
  const activeItem = items.find((i) => i.item_id === selectedItemId) ?? null;

  const loadItems = useCallback(async (projectId: string) => {
    try {
      const list = await api.listProjectItems(projectId);
      setItems(list);
      setSelectedItemId((prev) =>
        prev && list.some((i) => i.item_id === prev)
          ? prev
          : list[0]?.item_id ?? null,
      );
    } catch (err) {
      pushToast("error", String(err));
    }
  }, [pushToast]);

  useEffect(() => {
    if (selectedProjectId) {
      loadItems(selectedProjectId);
      const pv = projects.find((p) => p.project.project_id === selectedProjectId);
      setGlobsDraft(pv?.project.custom_globs.join(", ") ?? "");
    } else {
      setItems([]);
      setSelectedItemId(null);
    }
  }, [selectedProjectId, projects, loadItems]);

  useEffect(() => {
    if (activeItem && activeItem.item_type === "dotenv") {
      api
        .getDotenvPayload(activeItem.item_id)
        .then(setDotenvPayload)
        .catch((err) => pushToast("error", String(err)));
    } else {
      setDotenvPayload(null);
    }
  }, [activeItem, pushToast]);

  async function handleAddWorkspaceRoot() {
    const selected = await open({ directory: true, multiple: false });
    if (!selected || typeof selected !== "string" || !appState) return;
    const roots = Array.from(
      new Set([...appState.config.workspace_roots, selected]),
    );
    await api.setWorkspaceRoots(roots);
    await handleScanWorkspaces();
  }

  async function handleScanWorkspaces() {
    setScanning(true);
    try {
      const linked = await api.scanWorkspacesAndLink();
      await refreshAll();
      pushToast(
        "success",
        linked.length > 0
          ? `扫描完成，关联了 ${linked.length} 个项目：${linked.join(", ")}`
          : "工作区扫描完成",
      );
    } catch (err) {
      pushToast("error", String(err));
    } finally {
      setScanning(false);
    }
  }

  async function handleBindFolder() {
    const selected = await open({ directory: true, multiple: false });
    if (!selected || typeof selected !== "string") return;
    try {
      const proj = await api.bindLocalFolder(selected);
      await refreshAll();
      setSelectedProjectId(proj.project_id);
      pushToast("success", `已绑定目录到项目 ${proj.name}`);
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  async function handleAddSensitiveFile() {
    if (!activeProject) return;
    const defaultPath = activeProject.bindings[0]?.local_path;
    const selected = await open({
      directory: false,
      multiple: false,
      defaultPath,
    });
    if (!selected || typeof selected !== "string") return;
    try {
      const created = await api.enrollLocalFile(
        activeProject.project.project_id,
        selected,
      );
      await loadItems(activeProject.project.project_id);
      setSelectedItemId(created.item_id);
      await refreshProjectsAndConflicts();
      pushToast("success", `已纳管并加密同步 ${created.rel_path}`);
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  async function handleCreateDotenv() {
    if (!activeProject) return;
    const name = prompt("请输入要创建的 .env 文件相对路径", ".env.local");
    if (!name?.trim()) return;
    try {
      const created = await api.createProjectDotenv(
        activeProject.project.project_id,
        name.trim(),
      );
      await loadItems(activeProject.project.project_id);
      setSelectedItemId(created.item_id);
      await refreshProjectsAndConflicts();
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  async function handleSaveProjectGlobs() {
    if (!activeProject) return;
    const list = globsDraft
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    await api.setProjectCustomGlobs(activeProject.project.project_id, list);
    await refreshProjectsAndConflicts();
    setShowGlobsEditor(false);
    pushToast("success", "项目自定义 Glob 规则已更新");
  }

  const deviceId = appState?.config.device_id ?? "";

  return (
    <div className="flex h-full flex-col">
      {/* Top workspace toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800 bg-slate-900/60 px-5 py-3">
        <div className="flex flex-wrap items-center gap-2 text-xs text-slate-400">
          <span>代码工作区：</span>
          {appState?.config.workspace_roots.length ? (
            appState.config.workspace_roots.map((root) => (
              <span
                key={root}
                className="inline-flex items-center gap-1 rounded-md border border-slate-700 bg-slate-950 px-2 py-0.5 font-mono text-[11px] text-slate-300"
              >
                {root}
              </span>
            ))
          ) : (
            <span className="text-amber-400">
              尚未添加工作区根目录（添加后将自动识别新 clone 的项目）
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={handleAddWorkspaceRoot}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
          >
            <FolderPlus className="h-3.5 w-3.5" /> 添加工作区
          </button>
          <button
            type="button"
            onClick={handleScanWorkspaces}
            disabled={scanning}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-slate-800 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${scanning ? "animate-spin" : ""}`}
            />
            扫描工作区
          </button>
          <button
            type="button"
            onClick={handleBindFolder}
            className="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-2.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-500"
          >
            <Plus className="h-3.5 w-3.5" /> 绑定本地目录
          </button>
        </div>
      </div>

      <div className="flex min-h-0 flex-1">
        {/* Left column: projects list */}
        <div className="w-64 shrink-0 overflow-y-auto border-r border-slate-800 bg-slate-900/30 p-3">
          <div className="mb-2 px-2 text-[11px] font-medium uppercase tracking-wider text-slate-500">
            托管项目 ({projects.length})
          </div>
          {projects.length === 0 ? (
            <div className="rounded-xl border border-dashed border-slate-800 p-4 text-center text-xs text-slate-500">
              请添加代码工作区或手动绑定项目目录
            </div>
          ) : (
            <div className="space-y-1">
              {projects.map((pv) => {
                const selected = pv.project.project_id === selectedProjectId;
                return (
                  <button
                    key={pv.project.project_id}
                    type="button"
                    onClick={() => setSelectedProjectId(pv.project.project_id)}
                    className={`w-full rounded-xl px-3 py-2.5 text-left transition ${
                      selected
                        ? "bg-indigo-600/20 text-white ring-1 ring-indigo-500/40"
                        : "text-slate-300 hover:bg-slate-800/60"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="flex items-center gap-1.5 truncate text-sm font-medium">
                        <FolderGit2 className="h-4 w-4 shrink-0 text-indigo-400" />
                        <span className="truncate">{pv.project.name}</span>
                      </span>
                      {pv.conflict_count > 0 && (
                        <AlertTriangle className="h-3.5 w-3.5 shrink-0 text-amber-400" />
                      )}
                    </div>
                    <div className="mt-1 flex items-center justify-between text-[11px] text-slate-500">
                      <span className="truncate">
                        {pv.bindings.length > 0
                          ? `${pv.bindings.length} 个本地目录`
                          : "未绑定本机目录"}
                      </span>
                      <span>{pv.item_count} 项</span>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Middle column: project files & settings */}
        {activeProject ? (
          <>
            <div className="flex w-64 shrink-0 flex-col border-r border-slate-800 bg-slate-950/50">
              <div className="border-b border-slate-800 p-3.5">
                <div className="flex items-center justify-between">
                  <h3 className="truncate text-sm font-semibold text-white">
                    {activeProject.project.name}
                  </h3>
                  <label className="flex cursor-pointer items-center gap-1.5 text-[11px] text-slate-300">
                    <input
                      type="checkbox"
                      checked={activeProject.project.auto_sync}
                      onChange={async (e) => {
                        await api.setProjectAutoSync(
                          activeProject.project.project_id,
                          e.target.checked,
                        );
                        await refreshProjectsAndConflicts();
                      }}
                      className="rounded border-slate-600 bg-slate-800"
                    />
                    自动同步
                  </label>
                </div>
                {activeProject.project.git_remote_normalized && (
                  <p className="mt-1 truncate font-mono text-[10px] text-slate-500">
                    {activeProject.project.git_remote_normalized}
                  </p>
                )}

                <div className="mt-2.5 space-y-1">
                  {activeProject.bindings.map((b) => (
                    <div
                      key={b.local_path}
                      className="flex items-center justify-between gap-1 rounded bg-slate-900 px-2 py-1 text-[10px] text-slate-400"
                    >
                      <span className="truncate font-mono">{b.local_path}</span>
                      <button
                        type="button"
                        title="解除此目录绑定"
                        onClick={async () => {
                          await api.unbindLocalFolder(
                            activeProject.project.project_id,
                            b.local_path,
                          );
                          await refreshProjectsAndConflicts();
                        }}
                        className="text-slate-500 hover:text-rose-400"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  ))}
                  {activeProject.bindings.length === 0 && (
                    <button
                      type="button"
                      onClick={async () => {
                        const selected = await open({
                          directory: true,
                          multiple: false,
                        });
                        if (selected && typeof selected === "string") {
                          await api.bindLocalFolder(
                            selected,
                            activeProject.project.project_id,
                          );
                          await refreshAll();
                        }
                      }}
                      className="w-full rounded-lg border border-dashed border-indigo-500/40 py-1 text-[11px] text-indigo-300 hover:bg-indigo-500/10"
                    >
                      + 为此项目绑定本机目录
                    </button>
                  )}
                </div>

                <div className="mt-2.5 flex gap-1.5">
                  <button
                    type="button"
                    onClick={handleCreateDotenv}
                    className="flex-1 rounded-lg border border-slate-700 bg-slate-800 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
                  >
                    + .env 文件
                  </button>
                  <button
                    type="button"
                    onClick={handleAddSensitiveFile}
                    className="inline-flex flex-1 items-center justify-center gap-1 rounded-lg border border-slate-700 bg-slate-800 py-1 text-[11px] text-slate-200 hover:bg-slate-700"
                  >
                    <FilePlus2 className="h-3 w-3" /> 敏感文件
                  </button>
                </div>

                <button
                  type="button"
                  onClick={() => setShowGlobsEditor((v) => !v)}
                  className="mt-2 text-[11px] text-indigo-400 hover:underline"
                >
                  自定义 Glob 自动纳管规则
                </button>
                {showGlobsEditor && (
                  <div className="mt-2 space-y-1.5">
                    <input
                      type="text"
                      value={globsDraft}
                      onChange={(e) => setGlobsDraft(e.target.value)}
                      placeholder="例如: *.pem, config.local.json"
                      className="w-full rounded border border-slate-700 bg-slate-900 px-2 py-1 font-mono text-[11px] text-slate-100"
                    />
                    <button
                      type="button"
                      onClick={handleSaveProjectGlobs}
                      className="w-full rounded bg-indigo-600 py-1 text-[11px] text-white"
                    >
                      保存规则
                    </button>
                  </div>
                )}
              </div>

              <div className="flex-1 overflow-y-auto p-2">
                {items.length === 0 ? (
                  <div className="p-4 text-center text-xs text-slate-500">
                    暂无纳管文件，点击上方添加或同步
                  </div>
                ) : (
                  <div className="space-y-1">
                    {items.map((it) => {
                      const active = it.item_id === selectedItemId;
                      return (
                        <button
                          key={it.item_id}
                          type="button"
                          onClick={() => setSelectedItemId(it.item_id)}
                          className={`flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-left text-xs transition ${
                            active
                              ? "bg-slate-800 text-white"
                              : "text-slate-400 hover:bg-slate-900 hover:text-slate-200"
                          }`}
                        >
                          <span className="truncate font-mono">
                            {it.rel_path}
                          </span>
                          <span
                            className={`ml-2 shrink-0 rounded px-1.5 py-0.5 text-[10px] ${
                              it.status === "conflict"
                                ? "bg-amber-500/20 text-amber-300"
                                : it.status === "dirty"
                                  ? "bg-indigo-500/20 text-indigo-300"
                                  : "bg-slate-800 text-slate-500"
                            }`}
                          >
                            v{it.current_rev}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>
            </div>

            {/* Right panel: active file editor */}
            <div className="min-w-0 flex-1 bg-slate-950">
              {activeItem ? (
                activeItem.item_type === "dotenv" && dotenvPayload ? (
                  <StructuredEnvEditor
                    title={activeItem.rel_path}
                    subtitle={`项目：${activeProject.project.name} · Rev #${activeItem.current_rev}`}
                    deviceId={deviceId}
                    payload={dotenvPayload}
                    saving={savingEnv}
                    onOpenHistory={() =>
                      openHistory(
                        activeItem.item_id,
                        `${activeProject.project.name} / ${activeItem.rel_path}`,
                      )
                    }
                    onSave={async (next) => {
                      setSavingEnv(true);
                      try {
                        await api.saveDotenvPayload(activeItem.item_id, next);
                        setDotenvPayload(next);
                        await loadItems(activeProject.project.project_id);
                        await refreshProjectsAndConflicts();
                        pushToast("success", `${activeItem.rel_path} 已加密同步`);
                      } catch (err) {
                        pushToast("error", String(err));
                      } finally {
                        setSavingEnv(false);
                      }
                    }}
                  />
                ) : (
                  <ArbitraryFilePanel
                    item={activeItem}
                    onOpenHistory={() =>
                      openHistory(
                        activeItem.item_id,
                        `${activeProject.project.name} / ${activeItem.rel_path}`,
                      )
                    }
                    onUpdated={async () => {
                      await loadItems(activeProject.project.project_id);
                      await refreshProjectsAndConflicts();
                    }}
                  />
                )
              ) : (
                <div className="flex h-full items-center justify-center text-sm text-slate-500">
                  在左侧选择一个配置文件开始管理
                </div>
              )}
            </div>
          </>
        ) : (
          <div className="flex flex-1 items-center justify-center text-sm text-slate-500">
            选择一个项目查看其 `.env` 与本地敏感配置文件
          </div>
        )}
      </div>
    </div>
  );
}
