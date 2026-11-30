import { useEffect } from "react";
import { X } from "lucide-react";
import { api } from "./lib/api";
import { useAppStore } from "./store/useAppStore";
import { ConflictsView } from "./components/ConflictsView";
import { DevicesSecurityView } from "./components/DevicesSecurityView";
import { GlobalEnvView } from "./components/GlobalEnvView";
import { LockScreenView } from "./components/LockScreenView";
import { OnboardingView } from "./components/OnboardingView";
import { ProjectsView } from "./components/ProjectsView";
import { RevisionHistoryDrawer } from "./components/RevisionHistoryDrawer";
import { SettingsView } from "./components/SettingsView";
import { SidebarLayout } from "./components/SidebarLayout";

export default function App() {
  const appState = useAppStore((s) => s.appState);
  const activeTab = useAppStore((s) => s.activeTab);
  const toasts = useAppStore((s) => s.toasts);
  const dismissToast = useAppStore((s) => s.dismissToast);
  const refreshAll = useAppStore((s) => s.refreshAll);
  const refreshProjectsAndConflicts = useAppStore(
    (s) => s.refreshProjectsAndConflicts,
  );
  const pushToast = useAppStore((s) => s.pushToast);

  useEffect(() => {
    refreshAll();
    const unlistenPromise = api.onEngineEvent((ev) => {
      if (ev.type === "sync_completed") {
        refreshProjectsAndConflicts();
      } else if (ev.type === "conflict_detected") {
        pushToast("error", `检测到冲突：${ev.rel_path}`);
        refreshProjectsAndConflicts();
      } else if (ev.type === "repo_auto_linked") {
        pushToast(
          "success",
          `自动关联项目 ${ev.project_name} (${ev.local_path})`,
        );
        refreshAll();
      } else if (ev.type === "device_revoked") {
        pushToast("error", "当前设备访问权限已被吊销");
        refreshAll();
      } else if (ev.type === "lock_state_changed") {
        refreshAll();
      } else if (ev.type === "sync_error") {
        pushToast("error", ev.message);
      }
    });

    return () => {
      unlistenPromise.then((fn) => fn()).catch(() => {});
    };
  }, [refreshAll, refreshProjectsAndConflicts, pushToast]);

  const lockState = appState?.lock_state;

  return (
    <>
      {!appState ? (
        <div className="flex h-screen items-center justify-center bg-slate-950 text-xs text-slate-400">
          正在加载 Envo...
        </div>
      ) : lockState === "uninitialized" || lockState === "revoked" ? (
        <OnboardingView />
      ) : lockState === "locked" ? (
        <LockScreenView />
      ) : (
        <SidebarLayout>
          {activeTab === "projects" && <ProjectsView />}
          {activeTab === "global_env" && <GlobalEnvView />}
          {activeTab === "conflicts" && <ConflictsView />}
          {activeTab === "devices" && <DevicesSecurityView />}
          {activeTab === "settings" && <SettingsView />}
        </SidebarLayout>
      )}

      <RevisionHistoryDrawer />

      {/* Toast stack */}
      {toasts.length > 0 && (
        <div className="fixed bottom-4 right-4 z-50 flex max-w-sm flex-col gap-2">
          {toasts.map((t) => (
            <div
              key={t.id}
              className={`flex items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-xs shadow-xl ${
                t.kind === "error"
                  ? "border-rose-500/40 bg-rose-950/90 text-rose-100"
                  : t.kind === "success"
                    ? "border-emerald-500/40 bg-emerald-950/90 text-emerald-100"
                    : "border-slate-700 bg-slate-900/95 text-slate-100"
              }`}
            >
              <span>{t.text}</span>
              <button
                type="button"
                onClick={() => dismissToast(t.id)}
                className="text-slate-400 hover:text-white"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
