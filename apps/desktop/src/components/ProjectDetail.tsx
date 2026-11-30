import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FilePlus2, Plus, Settings2, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import type {
  ItemSummaryView,
  ProjectView,
  StructuredEnvPayload,
} from "../lib/types";
import { useAppStore } from "../store/useAppStore";
import { ArbitraryFilePanel } from "./ArbitraryFilePanel";
import { StructuredEnvEditor } from "./StructuredEnvEditor";

export function ProjectDetail({
  activeProject,
}: {
  activeProject: ProjectView;
}) {
  const mayLeaveEditor = useAppStore((s) => s.mayLeaveEditor);
  const appState = useAppStore((s) => s.appState);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const refreshProjectsAndConflicts = useAppStore(
    (s) => s.refreshProjectsAndConflicts,
  );
  const pushToast = useAppStore((s) => s.pushToast);
  const openHistory = useAppStore((s) => s.openHistory);
  const [items, setItems] = useState<ItemSummaryView[]>([]);
  const [selectedItemId, setSelectedItemId] = useState<string | null>(null);
  const [settings, setSettings] = useState(false);
  const [globsDraft, setGlobsDraft] = useState(
    activeProject.project.custom_globs.join(", "),
  );
  const [createPath, setCreatePath] = useState<string | null>(null);
  const activeItem = items.find((i) => i.item_id === selectedItemId);
  const projectId = activeProject.project.project_id;

  const loadItems = useCallback(
    async (projectId: string) => {
      try {
        const list = await api.listProjectItems(projectId);
        setItems(list);
        setSelectedItemId((prev) =>
          prev && list.some((i) => i.item_id === prev)
            ? prev
            : (list[0]?.item_id ?? null),
        );
      } catch (err) {
        pushToast("error", String(err));
      }
    },
    [pushToast],
  );

  useEffect(() => {
    loadItems(projectId);
  }, [projectId, activeProject, loadItems]);

  async function handleAddSensitiveFile() {
    if (!(await mayLeaveEditor())) return;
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
    if (!(await mayLeaveEditor())) return;
    const name = createPath;
    if (!name?.trim()) return;
    try {
      const created = await api.createProjectDotenv(
        activeProject.project.project_id,
        name.trim(),
      );
      await loadItems(activeProject.project.project_id);
      setSelectedItemId(created.item_id);
      setCreatePath(null);
      await refreshProjectsAndConflicts();
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  async function handleSaveProjectGlobs() {
    const list = globsDraft
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    await api.setProjectCustomGlobs(activeProject.project.project_id, list);
    await refreshProjectsAndConflicts();
    pushToast("success", "项目自定义 Glob 规则已更新");
  }

  return (
    <div className="flex h-full flex-col overflow-y-auto">
      <header className="flex shrink-0 items-center justify-between gap-3 border-b border-line px-4 py-3">
        <div className="min-w-0">
          <h1 className="truncate text-lg font-semibold">
            {activeProject.project.name}
          </h1>
          <p
            className="truncate font-mono text-xs text-muted"
            title={activeProject.bindings.map((b) => b.local_path).join("\n")}
          >
            {activeProject.bindings[0]?.local_path ??
              activeProject.project.git_remote_normalized ??
              "未绑定本机目录"}
            {activeProject.bindings.length > 1 &&
              ` · 共 ${activeProject.bindings.length} 个目录`}
          </p>
        </div>
        <div className="flex items-center gap-3">
          <label className="flex items-center gap-2 shrink-0 text-xs">
            <input
              type="checkbox"
              checked={activeProject.project.auto_sync}
              onChange={async (e) => {
                try {
                  await api.setProjectAutoSync(projectId, e.target.checked);
                  await refreshProjectsAndConflicts();
                } catch (err) {
                  pushToast("error", String(err));
                }
              }}
            />
            自动同步
          </label>
          <button
            className="action"
            aria-expanded={settings}
            onClick={() => setSettings(!settings)}
          >
            <Settings2 size={14} />
            {settings ? "返回文件" : "项目设置"}
          </button>
        </div>
      </header>
      <section hidden={!settings} className="page max-w-3xl space-y-6">
        <div>
          <h2 className="section-title">关联目录</h2>
          {activeProject.project.git_remote_normalized && (
            <p className="mt-1 truncate font-mono text-xs text-muted">
              {activeProject.project.git_remote_normalized}
            </p>
          )}

          <div className="mt-2.5 space-y-1">
            {activeProject.bindings.map((b) => (
              <div
                key={b.local_path}
                className="flex items-center justify-between gap-1 rounded bg-canvas px-3 py-2 text-xs text-muted"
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
                  className="p-2 text-muted hover:text-danger"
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
                className="w-full rounded-lg border border-dashed border-line py-1 text-[11px] text-ink hover:bg-selected"
              >
                + 为此项目绑定本机目录
              </button>
            )}
          </div>
        </div>
        <form
          onSubmit={(e) => {
            e.preventDefault();
            handleSaveProjectGlobs().catch((err) =>
              pushToast("error", String(err)),
            );
          }}
        >
          <label htmlFor="project-globs" className="section-title">
            自动纳管文件规则
          </label>
          <p className="my-2 text-xs text-muted">
            用逗号分隔多个 Glob 表达式。
          </p>
          <div className="flex gap-2">
            <input
              id="project-globs"
              className="field flex-1 font-mono"
              value={globsDraft}
              onChange={(e) => setGlobsDraft(e.target.value)}
              placeholder="*.pem, config.local.json"
            />
            <button className="action">保存规则</button>
          </div>
        </form>
      </section>
      <section hidden={settings} className="flex min-h-0 flex-1 flex-col">
        <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 px-4 pt-3 pb-1">
          <h2 className="text-xs font-medium text-muted">
            配置文件 <span className="ml-1">{items.length}</span>
          </h2>
          <div className="flex gap-2">
            <button
              className="action"
              onClick={() => setCreatePath(".env.local")}
            >
              <Plus size={14} />
              新建 .env
            </button>
            <button className="action" onClick={handleAddSensitiveFile}>
              <FilePlus2 size={14} />
              添加已有文件
            </button>
          </div>
        </div>
        {items.length > 0 && (
          <nav
            aria-label="配置文件列表"
            className="flex max-h-28 shrink-0 flex-wrap gap-x-2 overflow-y-auto border-b border-line px-4"
          >
            {items.map((it) => {
              const selected = it.item_id === selectedItemId;
              return (
                <button
                  key={it.item_id}
                  aria-pressed={selected}
                  title={it.rel_path}
                  className={`inline-flex max-w-full items-center gap-2 border-b-2 px-2 py-2 text-xs ${selected ? "border-ink text-ink" : "border-transparent text-muted hover:bg-wash"}`}
                  onClick={async () => {
                    if (!selected && (await mayLeaveEditor()))
                      setSelectedItemId(it.item_id);
                  }}
                >
                  <span className="truncate font-mono">{it.rel_path}</span>
                  <span className="text-muted">v{it.current_rev}</span>
                  {it.status !== "synced" && (
                    <span className="shrink-0 text-warning">
                      {it.status === "conflict" ? "冲突" : "待同步"}
                    </span>
                  )}
                </button>
              );
            })}
          </nav>
        )}
        {createPath !== null && (
          <form
            className="flex items-center gap-2 border-b border-line px-7 py-3"
            onSubmit={(e) => {
              e.preventDefault();
              handleCreateDotenv();
            }}
          >
            <label htmlFor="new-path" className="text-xs">
              相对路径
            </label>
            <input
              autoFocus
              required
              id="new-path"
              className="field flex-1 font-mono"
              value={createPath}
              onChange={(e) => setCreatePath(e.target.value)}
            />
            <button className="action primary">创建</button>
            <button
              type="button"
              className="action"
              onClick={() => setCreatePath(null)}
            >
              取消
            </button>
          </form>
        )}
        <div className="min-h-0 flex-1 overflow-auto">
          {activeItem ? (
            activeItem.item_type === "dotenv" ? (
              <DotenvFile
                key={activeItem.item_id}
                item={activeItem}
                deviceId={appState?.config.device_id ?? ""}
                onHistory={() =>
                  openHistory(
                    activeItem.item_id,
                    `${activeProject.project.name} / ${activeItem.rel_path}`,
                  )
                }
              />
            ) : (
              <ArbitraryFilePanel
                key={activeItem.item_id}
                item={activeItem}
                onOpenHistory={() =>
                  openHistory(
                    activeItem.item_id,
                    `${activeProject.project.name} / ${activeItem.rel_path}`,
                  )
                }
                onUpdated={async () => {
                  await loadItems(projectId);
                  await refreshProjectsAndConflicts();
                }}
              />
            )
          ) : (
            <div className="empty m-7">
              <h2 className="section-title">尚未添加配置文件</h2>
              <p>可以新建 .env，也可以添加项目中已有的文件。</p>
            </div>
          )}
        </div>
      </section>
    </div>
  );
}

function DotenvFile({
  item,
  deviceId,
  onHistory,
}: {
  item: ItemSummaryView;
  deviceId: string;
  onHistory: () => void;
}) {
  const [payload, setPayload] = useState<StructuredEnvPayload | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const pushToast = useAppStore((s) => s.pushToast);
  const refresh = useAppStore((s) => s.refreshProjectsAndConflicts);
  useEffect(() => {
    let current = true;
    api
      .getDotenvPayload(item.item_id)
      .then((data) => {
        if (current) {
          setPayload(data);
          setError("");
        }
      })
      .catch((err) => {
        if (current) setError(String(err));
      });
    return () => {
      current = false;
    };
  }, [item.item_id, item.current_rev]);
  if (error || !payload)
    return <p className="p-7 text-sm text-muted">{error || "正在读取变量…"}</p>;
  return (
    <StructuredEnvEditor
      title="环境变量"
      deviceId={deviceId}
      payload={payload}
      saving={saving}
      onOpenHistory={onHistory}
      onSave={async (next) => {
        setSaving(true);
        try {
          await api.saveDotenvPayload(item.item_id, next);
          setPayload(next);
          await refresh();
          pushToast("success", `${item.rel_path} 已保存并同步`);
        } catch (err) {
          pushToast("error", String(err));
        } finally {
          setSaving(false);
        }
      }}
    />
  );
}
