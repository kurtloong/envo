import { create } from "zustand";
import { api } from "../lib/api";
import type {
  AppStateView,
  ConflictView,
  DeviceView,
  ProjectView,
} from "../lib/types";

export type NavTab =
  "projects" | "global_env" | "conflicts" | "devices" | "settings";

export interface ToastMessage {
  id: string;
  kind: "info" | "success" | "error";
  text: string;
}

interface AppStore {
  appState: AppStateView | null;
  projects: ProjectView[];
  conflicts: ConflictView[];
  devices: DeviceView[];
  selectedProjectId: string | null;
  activeTab: NavTab;
  syncing: boolean;
  unsaved: boolean;
  setUnsaved: (value: boolean) => void;
  mayLeaveEditor: () => Promise<boolean>;
  toasts: ToastMessage[];
  historyItemId: string | null;
  historyItemLabel: string | null;

  setActiveTab: (tab: NavTab) => void;
  setSelectedProjectId: (id: string | null) => void;
  openHistory: (itemId: string, label: string) => void;
  closeHistory: () => void;
  pushToast: (kind: ToastMessage["kind"], text: string) => void;
  dismissToast: (id: string) => void;
  refreshAll: () => Promise<void>;
  refreshProjectsAndConflicts: () => Promise<void>;
  triggerSync: () => Promise<void>;
}

function selectExistingProject(
  projects: ProjectView[],
  selectedId: string | null,
) {
  return projects.some(({ project }) => project.project_id === selectedId)
    ? selectedId
    : (projects[0]?.project.project_id ?? null);
}

let refreshGeneration = 0;

export const useAppStore = create<AppStore>((set, get) => ({
  appState: null,
  projects: [],
  conflicts: [],
  devices: [],
  selectedProjectId: null,
  activeTab: "projects",
  syncing: false,
  unsaved: false,
  setUnsaved: (unsaved) => set({ unsaved }),
  mayLeaveEditor: async () =>
    !get().unsaved || window.confirm("变量修改尚未保存，确定放弃并离开吗？"),
  toasts: [],
  historyItemId: null,
  historyItemLabel: null,

  setActiveTab: (tab) => set({ activeTab: tab }),
  setSelectedProjectId: (id) => set({ selectedProjectId: id }),
  openHistory: (itemId, label) =>
    set({ historyItemId: itemId, historyItemLabel: label }),
  closeHistory: () => set({ historyItemId: null, historyItemLabel: null }),

  pushToast: (kind, text) => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts, { id, kind, text }] }));
    setTimeout(() => {
      get().dismissToast(id);
    }, 4500);
  },

  dismissToast: (id) =>
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),

  refreshAll: async () => {
    const generation = ++refreshGeneration;
    try {
      const appState = await api.getAppState();
      if (generation !== refreshGeneration) return;
      if (appState.lock_state !== "unlocked") {
        set({ appState, projects: [], conflicts: [], selectedProjectId: null, historyItemId: null, historyItemLabel: null });
        return;
      }
      set({ appState });
      const [projects, conflicts] = await Promise.all([api.listProjects(), api.listConflicts()]);
      if (generation !== refreshGeneration) return;
      set((s) => ({ projects, conflicts, selectedProjectId: selectExistingProject(projects, s.selectedProjectId) }));
    } catch (err) {
      if (generation === refreshGeneration) get().pushToast("error", String(err));
    }
  },

  refreshProjectsAndConflicts: () => get().refreshAll(),

  triggerSync: async () => {
    if (get().syncing) return;
    set({ syncing: true });
    try {
      const report = await api.syncNow();
      await get().refreshProjectsAndConflicts();
      if (report.conflicts.length > 0) {
        get().pushToast(
          "error",
          `同步完成，但有 ${report.conflicts.length} 个文件存在冲突`,
        );
      } else {
        get().pushToast(
          "success",
          `同步成功：拉取 ${report.pulled_items} 项，推送 ${report.pushed_items} 项`,
        );
      }
    } catch (err) {
      get().pushToast("error", `同步失败：${String(err)}`);
    } finally {
      set({ syncing: false });
    }
  },
}));
