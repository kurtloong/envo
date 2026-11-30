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
  const [newKey, setNewKey] = useState("");
  const [newVal, setNewVal] = useState("");

  useEffect(() => {
    setEntries(payload.entries);
    setDirty(false);
  }, [payload]);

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

  function updateEntry(idxKey: string, updater: (e: StructuredEntry) => StructuredEntry) {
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
    <div className="flex h-full flex-col">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-800 px-5 py-4">
        <div>
          <h2 className="text-base font-semibold text-white">{title}</h2>
          {subtitle && <p className="text-xs text-slate-400">{subtitle}</p>}
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setRevealAll((v) => !v)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800/80 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
          >
            {revealAll ? (
              <>
                <EyeOff className="h-3.5 w-3.5" /> 隐藏明文
              </>
            ) : (
              <>
                <Eye className="h-3.5 w-3.5" /> 显示全部
              </>
            )}
          </button>

          {onOpenHistory && (
            <button
              type="button"
              onClick={onOpenHistory}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800/80 px-2.5 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
            >
              <History className="h-3.5 w-3.5" /> 历史版本
            </button>
          )}

          <button
            type="button"
            disabled={!dirty || saving}
            onClick={() =>
              onSave({ schema_version: payload.schema_version || 1, entries })
            }
            className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-500 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "保存中..." : dirty ? "保存并同步 *" : "已保存"}
          </button>
        </div>
      </div>

      <div className="flex items-center gap-3 border-b border-slate-800/70 bg-slate-900/40 px-5 py-2.5">
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-slate-500" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="搜索 Key 或 Value..."
            className="w-full rounded-lg border border-slate-800 bg-slate-950 py-1.5 pl-8 pr-3 text-xs text-slate-100 outline-none focus:border-indigo-500"
          />
        </div>
        <span className="text-xs text-slate-500">
          共 {entries.length} 项变量
        </span>
      </div>

      <div className="flex-1 overflow-y-auto px-5 py-3">
        {filtered.length === 0 ? (
          <div className="rounded-xl border border-dashed border-slate-800 py-12 text-center text-xs text-slate-500">
            暂无匹配的环境变量，请在下方添加
          </div>
        ) : (
          <div className="space-y-2">
            {filtered.map((entry) => {
              const policy = getLocalPolicy(entry, deviceId);
              const val = getDisplayedValue(entry, deviceId);
              const isVisible = revealAll || Boolean(revealedKeys[entry.key]);

              return (
                <div
                  key={entry.key}
                  className="grid grid-cols-12 items-center gap-2 rounded-xl border border-slate-800/80 bg-slate-900/70 p-2.5"
                >
                  <div className="col-span-3 min-w-0">
                    <div className="truncate font-mono text-xs font-semibold text-indigo-300">
                      {entry.key}
                    </div>
                    {policy === "override" && (
                      <span className="mt-0.5 inline-block rounded bg-amber-500/15 px-1.5 py-0.5 text-[10px] text-amber-300">
                        仅本机覆写（共享值: {entry.base_value || "<空>"}）
                      </span>
                    )}
                    {policy === "omit" && (
                      <span className="mt-0.5 inline-block rounded bg-slate-700/70 px-1.5 py-0.5 text-[10px] text-slate-300">
                        本机已忽略
                      </span>
                    )}
                  </div>

                  <div className="col-span-4 flex items-center gap-1">
                    <input
                      type={isVisible ? "text" : "password"}
                      disabled={policy === "omit"}
                      value={val}
                      onChange={(e) => handleValueChange(entry, e.target.value)}
                      className="w-full rounded-lg border border-slate-800 bg-slate-950 px-2.5 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-indigo-500 disabled:opacity-40"
                    />
                    <button
                      type="button"
                      title="显示/隐藏"
                      onClick={() =>
                        setRevealedKeys((m) => ({
                          ...m,
                          [entry.key]: !m[entry.key],
                        }))
                      }
                      className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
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
                      className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-200"
                    >
                      {copiedKey === entry.key ? (
                        <Check className="h-3.5 w-3.5 text-emerald-400" />
                      ) : (
                        <Copy className="h-3.5 w-3.5" />
                      )}
                    </button>
                  </div>

                  <div className="col-span-2">
                    <select
                      value={entry.platform_scope}
                      onChange={(e) =>
                        updateEntry(entry.key, (it) => ({
                          ...it,
                          platform_scope: e.target.value as PlatformScope,
                        }))
                      }
                      className="w-full rounded-lg border border-slate-800 bg-slate-950 px-2 py-1.5 text-xs text-slate-200 outline-none"
                    >
                      <option value="all">全平台</option>
                      <option value="macos">仅 macOS</option>
                      <option value="windows">仅 Windows</option>
                    </select>
                  </div>

                  <div className="col-span-2">
                    <select
                      value={policy}
                      onChange={(e) =>
                        handlePolicyChange(entry, e.target.value as LocalPolicy)
                      }
                      className="w-full rounded-lg border border-slate-800 bg-slate-950 px-2 py-1.5 text-xs text-slate-200 outline-none"
                    >
                      <option value="shared">共享值</option>
                      <option value="override">仅本机覆写</option>
                      <option value="omit">本机忽略</option>
                    </select>
                  </div>

                  <div className="col-span-1 flex justify-end">
                    <button
                      type="button"
                      title="删除变量"
                      onClick={() => {
                        setEntries((prev) =>
                          prev.filter((x) => x.key !== entry.key),
                        );
                        setDirty(true);
                      }}
                      className="rounded-lg p-1.5 text-slate-500 hover:bg-rose-500/15 hover:text-rose-400"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <form
        onSubmit={handleAddKey}
        className="flex items-center gap-2 border-t border-slate-800 bg-slate-900/60 px-5 py-3"
      >
        <input
          type="text"
          value={newKey}
          onChange={(e) => setNewKey(e.target.value)}
          placeholder="NEW_VARIABLE_KEY"
          className="w-56 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-indigo-500"
        />
        <input
          type="text"
          value={newVal}
          onChange={(e) => setNewVal(e.target.value)}
          placeholder="变量值..."
          className="flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-1.5 font-mono text-xs text-slate-100 outline-none focus:border-indigo-500"
        />
        <button
          type="submit"
          className="inline-flex items-center gap-1 rounded-lg bg-slate-800 px-3 py-1.5 text-xs font-medium text-slate-200 hover:bg-slate-700"
        >
          <Plus className="h-3.5 w-3.5" /> 添加
        </button>
      </form>
    </div>
  );
}
