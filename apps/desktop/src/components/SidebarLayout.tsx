import type { ReactNode } from "react";
import {
  AlertTriangle,
  FolderGit2,
  Lock,
  RefreshCw,
  Settings,
  Shield,
  ShieldCheck,
  Terminal,
} from "lucide-react";
import { api } from "../lib/api";
import { type NavTab, useAppStore } from "../store/useAppStore";

interface SidebarLayoutProps {
  children: ReactNode;
}

export function SidebarLayout({ children }: SidebarLayoutProps) {
  const appState = useAppStore((s) => s.appState);
  const activeTab = useAppStore((s) => s.activeTab);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const conflicts = useAppStore((s) => s.conflicts);
  const syncing = useAppStore((s) => s.syncing);
  const triggerSync = useAppStore((s) => s.triggerSync);
  const refreshAll = useAppStore((s) => s.refreshAll);

  const navItems: Array<{
    id: NavTab;
    label: string;
    icon: typeof FolderGit2;
    badge?: number;
  }> = [
    { id: "projects", label: "项目配置", icon: FolderGit2 },
    { id: "global_env", label: "全局环境变量", icon: Terminal },
    {
      id: "conflicts",
      label: "冲突中心",
      icon: AlertTriangle,
      badge: conflicts.length,
    },
    { id: "devices", label: "设备与安全", icon: Shield },
    { id: "settings", label: "偏好设置", icon: Settings },
  ];

  async function handleLock() {
    await api.lockVault();
    await refreshAll();
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-slate-950 text-slate-100">
      <aside className="flex w-56 shrink-0 flex-col border-r border-slate-800 bg-slate-900/80">
        <div className="flex items-center gap-2.5 border-b border-slate-800 px-4 py-4">
          <div className="rounded-xl bg-indigo-500/20 p-2 text-indigo-400">
            <ShieldCheck className="h-5 w-5" />
          </div>
          <div className="min-w-0">
            <div className="text-sm font-semibold text-white">Envo</div>
            <div className="truncate text-[11px] text-slate-400">
              {appState?.config.device_name}
            </div>
          </div>
        </div>

        <nav className="flex-1 space-y-1 p-3">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveTab(item.id)}
                className={`flex w-full items-center justify-between rounded-xl px-3 py-2 text-xs font-medium transition ${
                  active
                    ? "bg-indigo-600 text-white shadow-sm"
                    : "text-slate-300 hover:bg-slate-800 hover:text-white"
                }`}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  {item.label}
                </span>
                {item.badge !== undefined && item.badge > 0 && (
                  <span className="rounded-full bg-amber-500 px-1.5 py-0.5 text-[10px] font-bold text-slate-950">
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <div className="space-y-2 border-t border-slate-800 p-3">
          <div className="px-1 text-[11px] text-slate-500">
            {appState?.last_synced_at
              ? `上次同步：${new Date(appState.last_synced_at).toLocaleTimeString()}`
              : "端到端零知识加密"}
          </div>
          <button
            type="button"
            disabled={syncing}
            onClick={triggerSync}
            className="flex w-full items-center justify-center gap-1.5 rounded-xl bg-slate-800 py-2 text-xs font-medium text-slate-200 hover:bg-slate-700 disabled:opacity-50"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
            />
            {syncing ? "同步中..." : "立即同步"}
          </button>
          <button
            type="button"
            onClick={handleLock}
            className="flex w-full items-center justify-center gap-1.5 rounded-xl border border-slate-800 py-1.5 text-xs text-slate-400 hover:bg-slate-800 hover:text-slate-200"
          >
            <Lock className="h-3.5 w-3.5" />
            锁定保险库
          </button>
        </div>
      </aside>

      <main className="min-w-0 flex-1 overflow-hidden">{children}</main>
    </div>
  );
}
