import type { ReactNode } from "react";
import {
  AlertTriangle,
  FolderGit2,
  Lock,
  RefreshCw,
  Settings,
  Shield,
  Monitor,
  Terminal,
} from "lucide-react";
import { Wordmark } from "./Wordmark";
import { api } from "../lib/api";
import { type NavTab, useAppStore } from "../store/useAppStore";

interface SidebarLayoutProps {
  children: ReactNode;
}

export function SidebarLayout({ children }: SidebarLayoutProps) {
  const appState = useAppStore((s) => s.appState);
  const activeTab = useAppStore((s) => s.activeTab);
  const setActiveTab = useAppStore((s) => s.setActiveTab);
  const mayLeaveEditor = useAppStore((s) => s.mayLeaveEditor);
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
    { id: "projects", label: "项目", icon: FolderGit2 },
    { id: "global_env", label: "全局环境变量", icon: Terminal },
    {
      id: "conflicts",
      label: "同步冲突",
      icon: AlertTriangle,
      badge: conflicts.length,
    },
    { id: "devices", label: "设备与安全", icon: Shield },
    { id: "settings", label: "偏好设置", icon: Settings },
  ];

  async function handleLock() {
    if (!(await mayLeaveEditor())) return;
    await api.lockVault();
    await refreshAll();
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-surface text-ink">
      <aside className="flex w-44 shrink-0 flex-col border-r border-line bg-canvas lg:w-52">
        <div className="px-6 py-6">
          <Wordmark />
        </div>
        <nav aria-label="主导航" className="flex-1 space-y-1 px-3">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={async () => {
                  if (activeTab !== item.id && !(await mayLeaveEditor()))
                    return;
                  setActiveTab(item.id);
                }}
                aria-current={active ? "page" : undefined}
                className="nav-link"
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4" />
                  {item.label}
                </span>
                {item.badge !== undefined && item.badge > 0 && (
                  <span className="ml-auto rounded bg-warning-wash px-1.5 text-xs text-warning">
                    {item.badge}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <div className="space-y-2 border-t border-line p-4">
          <div className="flex items-center gap-2 text-xs font-medium">
            <Monitor size={15} />
            <span className="truncate">{appState?.config.device_name}</span>
          </div>
          <div className="px-1 text-[11px] text-muted">
            {appState?.last_synced_at
              ? `上次同步：${new Date(appState.last_synced_at).toLocaleTimeString()}`
              : "尚无同步记录"}
          </div>
          <button
            type="button"
            disabled={syncing}
            onClick={triggerSync}
            className="flex w-full items-center justify-center gap-1.5 rounded-md bg-wash py-2 text-xs font-medium text-body hover:bg-selected disabled:opacity-50"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
            />
            {syncing ? "同步中..." : "立即同步"}
          </button>
          <button
            type="button"
            onClick={handleLock}
            className="flex w-full items-center justify-center gap-1.5 rounded-md border border-line py-1.5 text-xs text-muted hover:bg-wash hover:text-body"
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
