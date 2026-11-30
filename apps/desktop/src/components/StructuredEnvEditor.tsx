import { useEffect, useMemo, useState } from "react";
import {
  Check,
  Copy,
  Eye,
  EyeOff,
  History,
  Plus,
  Save,
  Search,
  Trash2,
} from "lucide-react";
import { useAppStore } from "../store/useAppStore";
import type {
  DeviceOverride,
  PlatformScope,
  StructuredEntry,
  StructuredEnvPayload,
} from "../lib/types";

interface StructuredEnvEditorProps {
  title: string;
  subtitle?: string;
  deviceId: string;
  payload: StructuredEnvPayload;
  saving?: boolean;
  onSave: (next: StructuredEnvPayload) => Promise<void>;
  onOpenHistory?: () => void;
}

type LocalPolicy = "shared" | "override" | "omit";

function getLocalPolicy(entry: StructuredEntry, deviceId: string): LocalPolicy {
  const ov = entry.device_overrides[deviceId];
  if (!ov) return "shared";
  return ov.mode === "override" ? "override" : "omit";
}

function getDisplayedValue(entry: StructuredEntry, deviceId: string): string {
  const ov = entry.device_overrides[deviceId];
  if (ov?.mode === "override") return ov.value;
  return entry.base_value;
}

export function StructuredEnvEditor({
  title,
  subtitle,
  deviceId,
  payload,
  saving,
  onSave,
  onOpenHistory,
}: StructuredEnvEditorProps) {
  const [entries, setEntries] = useState<StructuredEntry[]>(payload.entries);
  const [dirty, setDirty] = useState(false);
  const [search, setSearch] = useState("");
  const [revealAll, setRevealAll] = useState(false);
  const [revealedKeys, setRevealedKeys] = useState<Record<string, boolean>>({});
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const setUnsaved = useAppStore((s) => s.setUnsaved);
  const [newKey, setNewKey] = useState("");
  const [newVal, setNewVal] = useState("");

  useEffect(() => {
    setEntries(payload.entries);
    setDirty(false);
  }, [payload]);

  useEffect(() => {
    setUnsaved(dirty || (adding && Boolean(newKey || newVal)));
    return () => setUnsaved(false);
  }, [dirty, adding, newKey, newVal, setUnsaved]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return entries;
    return entries.filter(
      (e) =>
        e.key.toLowerCase().includes(q) ||
        e.base_value.toLowerCase().includes(q) ||
        (e.device_overrides[deviceId]?.mode === "override" &&
          e.device_overrides[deviceId].value.toLowerCase().includes(q)),
    );
  }, [entries, search, deviceId]);

  function updateEntry(
    idxKey: string,
    updater: (e: StructuredEntry) => StructuredEntry,
  ) {
    setEntries((prev) =>
      prev.map((item) => (item.key === idxKey ? updater(item) : item)),
    );
    setDirty(true);
  }

  function handleAddKey(e: React.FormEvent) {
    e.preventDefault();
    const k = newKey.trim();
    if (!k) return;
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(k)) {
      alert("变量名仅允许字母、数字和下划线，且不能以数字开头");
      return;
    }
    if (entries.some((x) => x.key === k)) {
      alert(`变量 ${k} 已存在`);
      return;
    }
    const maxOrder = entries.reduce((m, x) => Math.max(m, x.order), -1);
    setEntries((prev) => [
      ...prev,
      {
        key: k,
        base_value: newVal,
        platform_scope: "all",
        device_overrides: {},
        comment: null,
        order: maxOrder + 1,
      },
    ]);
    setSearch("");
    setAdding(false);
    setNewKey("");
    setNewVal("");
    setDirty(true);
  }

  function handlePolicyChange(entry: StructuredEntry, nextPolicy: LocalPolicy) {
    updateEntry(entry.key, (e) => {
      const nextOverrides: Record<string, DeviceOverride> = {
        ...e.device_overrides,
      };
      if (nextPolicy === "shared") {
        delete nextOverrides[deviceId];
      } else if (nextPolicy === "override") {
        const curVal =
          e.device_overrides[deviceId]?.mode === "override"
            ? e.device_overrides[deviceId].value
            : e.base_value;
        nextOverrides[deviceId] = { mode: "override", value: curVal };
      } else {
        nextOverrides[deviceId] = { mode: "omit" };
      }
      return { ...e, device_overrides: nextOverrides };
    });
  }

  function handleValueChange(entry: StructuredEntry, val: string) {
    const policy = getLocalPolicy(entry, deviceId);
    updateEntry(entry.key, (e) => {
      if (policy === "override") {
        return {
          ...e,
          device_overrides: {
            ...e.device_overrides,
            [deviceId]: { mode: "override", value: val },
          },
        };
      }
      return { ...e, base_value: val };
    });
  }

  return (
    <div className="env-editor">
      <header className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold tracking-tight">{title}</h2>
          {subtitle && <p className="mt-1 text-xs text-muted">{subtitle}</p>}
        </div>
        <div className="flex items-center gap-2">
          {onOpenHistory && (
            <button type="button" className="action" onClick={onOpenHistory}>
              <History size={14} />
              历史版本
            </button>
          )}
          {dirty && (
            <button
              type="button"
              onClick={() =>
                onSave({ schema_version: payload.schema_version || 1, entries })
              }
              disabled={saving}
              className="action primary"
            >
              <Save size={14} />
              {saving ? "保存中…" : "保存并同步"}
            </button>
          )}
          <button
            type="button"
            className={`action ${dirty ? "" : "primary"}`}
            aria-expanded={adding}
            onClick={() => setAdding(true)}
          >
            <Plus size={14} />
            添加变量
          </button>
        </div>
      </header>
      {adding && (
        <form
          className="mb-4 rounded-md border border-line bg-canvas p-4"
          onSubmit={handleAddKey}
        >
          <div className="grid grid-cols-2 gap-3">
            <label className="text-xs font-medium">
              变量名
              <input
                autoFocus
                required
                className="field mt-1 block w-full font-mono"
                value={newKey}
                onChange={(e) => setNewKey(e.target.value)}
                placeholder="API_KEY"
              />
            </label>
            <label className="text-xs font-medium">
              变量值
              <input
                type="password"
                className="field mt-1 block w-full font-mono"
                value={newVal}
                onChange={(e) => setNewVal(e.target.value)}
                autoComplete="off"
              />
            </label>
          </div>
          <div className="mt-3 flex justify-end gap-2">
            <button
              type="button"
              className="action"
              onClick={() => {
                setAdding(false);
                setNewKey("");
                setNewVal("");
              }}
            >
              取消
            </button>
            <button className="action primary">加入列表</button>
          </div>
        </form>
      )}
      <div className="mb-3 flex items-center justify-between gap-3">
        <div className="relative w-full max-w-sm">
          <Search size={14} className="absolute left-3 top-2.5 text-muted" />
          <input
            type="search"
            aria-label="搜索变量名或值"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="搜索变量名或值…"
            className="field w-full pl-9 text-xs"
          />
        </div>
        <button
          type="button"
          aria-pressed={revealAll}
          onClick={() => {
            setRevealAll(!revealAll);
            setRevealedKeys({});
          }}
          className="action"
        >
          {revealAll ? <EyeOff size={14} /> : <Eye size={14} />}
          {revealAll ? "隐藏全部" : "显示全部"}
        </button>
      </div>
      <div>
        {filtered.length === 0 ? (
          <div className="empty">
            <h3 className="section-title">
              {entries.length ? "没有匹配的变量" : "尚未添加变量"}
            </h3>
            {entries.length ? (
              <button onClick={() => setSearch("")} className="underline">
                清除搜索
              </button>
            ) : (
              <p>点击「添加变量」录入第一组名称和值。</p>
            )}
          </div>
        ) : (
          <div className="overflow-x-auto rounded-lg border border-line">
            <div className="min-w-[505px] divide-y divide-line">
              <div className="env-row bg-canvas text-xs text-muted">
                <span>变量名</span>
                <span>变量值</span>
                <span>适用平台</span>
                <span>本机策略</span>
              </div>
              {filtered.map((entry) => {
                const policy = getLocalPolicy(entry, deviceId);
                const val = getDisplayedValue(entry, deviceId);
                const isVisible = revealedKeys[entry.key] ?? revealAll;

                return (
                  <div key={entry.key} className="env-row">
                    <div className="min-w-0">
                      <div
                        title={entry.key}
                        className="truncate font-mono text-xs font-semibold text-ink"
                      >
                        {entry.key}
                      </div>
                      {policy === "override" && (
                        <span className="mt-0.5 inline-block rounded bg-warning-wash px-1.5 py-0.5 text-[10px] text-warning">
                          仅本机覆写（共享值:{" "}
                          {isVisible ? entry.base_value || "<空>" : "••••••"}）
                        </span>
                      )}
                      {policy === "omit" && (
                        <span className="mt-0.5 inline-block rounded bg-selected px-1.5 py-0.5 text-[10px] text-body">
                          本机已忽略
                        </span>
                      )}
                    </div>

                    <div className="min-w-0 flex items-center gap-1">
                      <input
                        aria-label={`${entry.key} 的值`}
                        type={isVisible ? "text" : "password"}
                        disabled={policy === "omit"}
                        value={val}
                        onChange={(e) =>
                          handleValueChange(entry, e.target.value)
                        }
                        className="w-full rounded-lg border border-line bg-surface px-2.5 py-1.5 font-mono text-xs text-ink outline-none focus:border-strong disabled:opacity-40"
                      />
                      <button
                        type="button"
                        title="显示/隐藏"
                        onClick={() =>
                          setRevealedKeys((m) => ({
                            ...m,
                            [entry.key]: !isVisible,
                          }))
                        }
                        className="rounded-lg p-1.5 text-muted hover:bg-wash hover:text-body"
                      >
                        {isVisible ? (
                          <EyeOff className="h-3.5 w-3.5" />
                        ) : (
                          <Eye className="h-3.5 w-3.5" />
                        )}
                      </button>
                      <button
                        type="button"
                        title="复制值"
                        onClick={() => {
                          navigator.clipboard.writeText(val);
                          setCopiedKey(entry.key);
                          setTimeout(() => setCopiedKey(null), 1500);
                        }}
                        className="rounded-lg p-1.5 text-muted hover:bg-wash hover:text-body"
                      >
                        {copiedKey === entry.key ? (
                          <Check className="h-3.5 w-3.5 text-success" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" />
                        )}
                      </button>
                    </div>

                    <div className="min-w-0">
                      <select
                        aria-label={`${entry.key} 的适用平台`}
                        value={entry.platform_scope}
                        onChange={(e) =>
                          updateEntry(entry.key, (it) => ({
                            ...it,
                            platform_scope: e.target.value as PlatformScope,
                          }))
                        }
                        className="w-full rounded-lg border border-line bg-surface px-2 py-1.5 text-xs text-body outline-none"
                      >
                        <option value="all">全平台</option>
                        <option value="macos">仅 macOS</option>
                        <option value="windows">仅 Windows</option>
                      </select>
                    </div>

                    <div className="min-w-0">
                      <select
                        aria-label={`${entry.key} 的本机策略`}
                        value={policy}
                        onChange={(e) =>
                          handlePolicyChange(
                            entry,
                            e.target.value as LocalPolicy,
                          )
                        }
                        className="w-full rounded-lg border border-line bg-surface px-2 py-1.5 text-xs text-body outline-none"
                      >
                        <option value="shared">共享值</option>
                        <option value="override">仅本机覆写</option>
                        <option value="omit">本机忽略</option>
                      </select>
                    </div>

                    <div className="flex justify-end">
                      <button
                        type="button"
                        title="删除变量"
                        onClick={() => {
                          setEntries((prev) =>
                            prev.filter((x) => x.key !== entry.key),
                          );
                          setDirty(true);
                        }}
                        className="rounded-lg p-1.5 text-muted hover:bg-danger-wash hover:text-danger"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
      <p className="mt-3 text-xs text-muted" aria-live="polite">
        {search
          ? `匹配 ${filtered.length} 项，共 ${entries.length} 项`
          : `共 ${entries.length} 个变量`}
        {dirty && " · 有未保存的修改"}
      </p>
    </div>
  );
}
