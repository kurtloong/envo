import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Folder,
  FolderGit2,
  FolderPlus,
  Plus,
  RefreshCw,
  Search,
} from "lucide-react";
import { api } from "../lib/api";
import { useAppStore } from "../store/useAppStore";
import { ProjectDetail } from "./ProjectDetail";

export function ProjectsView() {
  const appState = useAppStore((s) => s.appState);
  const projects = useAppStore((s) => s.projects);
  const selectedProjectId = useAppStore((s) => s.selectedProjectId);
  const setSelectedProjectId = useAppStore((s) => s.setSelectedProjectId);
  const mayLeaveEditor = useAppStore((s) => s.mayLeaveEditor);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const pushToast = useAppStore((s) => s.pushToast);
  const [scanning, setScanning] = useState(false);
  const [search, setSearch] = useState("");
  const active = projects.find(
    (p) => p.project.project_id === selectedProjectId,
  );
  const roots = appState?.config.workspace_roots ?? [];
  const query = search.trim().toLowerCase();
  const matches = projects.filter(({ project, bindings }) =>
    [
      project.name,
      project.git_remote_normalized,
      ...bindings.map((b) => b.local_path),
    ].some((value) => value?.toLowerCase().includes(query)),
  );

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
    if (!(await mayLeaveEditor())) return;
    try {
      const proj = await api.bindLocalFolder(selected);
      await refreshAll();
      setSelectedProjectId(proj.project_id);
      pushToast("success", `已绑定目录到项目 ${proj.name}`);
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  return (
    <div className="project-workbench flex h-full flex-col">
      <header className="flex shrink-0 items-center justify-between gap-3 border-b border-line px-4 py-2.5">
        <div className="flex min-w-0 items-center gap-2 text-xs text-muted">
          <Folder size={15} className="shrink-0" />
          <span className="shrink-0 font-medium text-ink">工作区</span>
          <span className="max-h-16 overflow-y-auto break-all font-mono">
            {roots.length ? roots.join(" · ") : "尚未添加目录"}
          </span>
        </div>
        <div className="flex shrink-0 gap-2">
          <button className="action" onClick={handleAddWorkspaceRoot}>
            <FolderPlus size={14} />
            添加工作区
          </button>
          <button
            className="action"
            onClick={handleScanWorkspaces}
            disabled={scanning || !roots.length}
          >
            <RefreshCw size={14} className={scanning ? "animate-spin" : ""} />
            {scanning ? "扫描中…" : "扫描"}
          </button>
          <button className="action primary" onClick={handleBindFolder}>
            <Plus size={14} />
            绑定本地目录
          </button>
        </div>
      </header>
      {active ? (
        <div className="flex min-h-0 flex-1">
          <aside
            aria-label="项目列表"
            className="flex w-40 shrink-0 flex-col border-r border-line bg-canvas lg:w-48 xl:w-56"
          >
            <div className="px-3 pt-4 pb-2">
              <h2 className="section-title mb-2">
                项目{" "}
                <span className="ml-1 font-normal text-muted">
                  {projects.length}
                </span>
              </h2>
              <div className="relative">
                <Search
                  size={13}
                  className="absolute left-2 top-2 text-muted"
                />
                <input
                  className="field w-full py-1.5 pl-7 text-xs"
                  type="search"
                  aria-label="搜索项目"
                  placeholder="搜索名称或路径"
                  value={search}
                  onChange={(e) => setSearch(e.target.value)}
                />
              </div>
            </div>
            <div className="min-h-0 flex-1 overflow-y-auto px-2 pb-3">
              {matches.map(
                ({ project, item_count, conflict_count, bindings }) => {
                  const selected =
                    project.project_id === active.project.project_id;
                  return (
                    <button
                      key={project.project_id}
                      aria-pressed={selected}
                      title={
                        bindings.map((b) => b.local_path).join("\n") ||
                        project.name
                      }
                      className={`block w-full rounded-md px-2 py-2 text-left ${selected ? "bg-selected" : "hover:bg-wash"}`}
                      onClick={async () => {
                        if (!selected && (await mayLeaveEditor()))
                          setSelectedProjectId(project.project_id);
                      }}
                    >
                      <span className="flex items-center gap-1.5 text-sm font-medium">
                        <FolderGit2 size={14} className="shrink-0 text-muted" />
                        <span className="truncate">{project.name}</span>
                      </span>
                      <span className="mt-0.5 block pl-5 text-[11px] text-muted">
                        {item_count} 个文件 ·{" "}
                        {project.auto_sync ? "自动同步" : "手动同步"}
                        {conflict_count > 0 && (
                          <span className="text-warning">
                            {" "}
                            · {conflict_count} 个冲突
                          </span>
                        )}
                      </span>
                    </button>
                  );
                },
              )}
              {!matches.length && (
                <p className="p-2 text-xs text-muted">没有匹配的项目</p>
              )}
            </div>
          </aside>
          <div className="min-w-0 flex-1">
            <ProjectDetail
              key={active.project.project_id}
              activeProject={active}
            />
          </div>
        </div>
      ) : (
        <div className="empty m-5">
          <h2 className="section-title">尚未绑定项目</h2>
          <p>绑定一个本地目录，或添加工作区来扫描项目。</p>
        </div>
      )}
    </div>
  );
}
