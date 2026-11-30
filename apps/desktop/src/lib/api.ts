import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppConfig,
  AppStateView,
  ConflictView,
  DeviceView,
  EngineEvent,
  FileConflictStrategy,
  FilePreviewView,
  GlobalEnvApplyReport,
  ItemSummaryView,
  KeyConflictResolution,
  LocalProject,
  PlatformScope,
  ProjectView,
  RevisionInfoView,
  RevisionPreview,
  StructuredEnvPayload,
  SyncReport,
  VaultStatusDto,
} from "./types";

export const api = {
  getAppState: () => invoke<AppStateView>("get_app_state"),
  checkServerStatus: (serverUrl: string) =>
    invoke<VaultStatusDto>("check_server_status", { serverUrl }),
  initVault: (
    serverUrl: string,
    setupToken: string,
    deviceName: string,
    masterPassword: string,
  ) =>
    invoke<string>("init_vault", {
      serverUrl,
      setupToken,
      deviceName,
      masterPassword,
    }),
  loginDevice: (
    serverUrl: string,
    deviceName: string,
    masterPassword: string,
  ) =>
    invoke<void>("login_device", {
      serverUrl,
      deviceName,
      masterPassword,
    }),
  recoverVaultWithKey: (
    serverUrl: string,
    recoveryKey: string,
    newMasterPassword: string,
    deviceName: string,
  ) =>
    invoke<void>("recover_vault_with_key", {
      serverUrl,
      recoveryKey,
      newMasterPassword,
      deviceName,
    }),
  unlockWithPassword: (masterPassword: string) =>
    invoke<void>("unlock_with_password", { masterPassword }),
  lockVault: () => invoke<void>("lock_vault"),
  changeMasterPassword: (currentPassword: string, newPassword: string) =>
    invoke<void>("change_master_password", { currentPassword, newPassword }),
  syncNow: () => invoke<SyncReport>("sync_now"),
  updateSettings: (config: AppConfig) =>
    invoke<AppConfig>("update_settings", { config }),
  setWorkspaceRoots: (roots: string[]) =>
    invoke<AppConfig>("set_workspace_roots", { roots }),
  scanWorkspacesAndLink: () => invoke<string[]>("scan_workspaces_and_link"),
  listProjects: () => invoke<ProjectView[]>("list_projects"),
  bindLocalFolder: (localDir: string, projectIdOverride?: string) =>
    invoke<LocalProject>("bind_local_folder", {
      localDir,
      projectIdOverride: projectIdOverride ?? null,
    }),
  unbindLocalFolder: (projectId: string, localPath: string) =>
    invoke<void>("unbind_local_folder", { projectId, localPath }),
  setProjectAutoSync: (projectId: string, autoSync: boolean) =>
    invoke<void>("set_project_auto_sync", { projectId, autoSync }),
  setProjectCustomGlobs: (projectId: string, customGlobs: string[]) =>
    invoke<void>("set_project_custom_globs", { projectId, customGlobs }),
  listProjectItems: (projectId: string) =>
    invoke<ItemSummaryView[]>("list_project_items", { projectId }),
  enrollLocalFile: (projectId: string, filePath: string) =>
    invoke<ItemSummaryView>("enroll_local_file", { projectId, filePath }),
  createProjectDotenv: (projectId: string, relPath: string) =>
    invoke<ItemSummaryView>("create_project_dotenv", { projectId, relPath }),
  getDotenvPayload: (itemId: string) =>
    invoke<StructuredEnvPayload>("get_dotenv_payload", { itemId }),
  saveDotenvPayload: (itemId: string, payload: StructuredEnvPayload) =>
    invoke<void>("save_dotenv_payload", { itemId, payload }),
  getGlobalEnvPayload: () =>
    invoke<StructuredEnvPayload>("get_global_env_payload"),
  saveGlobalEnvPayload: (payload: StructuredEnvPayload) =>
    invoke<GlobalEnvApplyReport>("save_global_env_payload", { payload }),
  uninstallGlobalEnv: () => invoke<void>("uninstall_global_env"),
  getFilePreview: (itemId: string) =>
    invoke<FilePreviewView>("get_file_preview", { itemId }),
  updateItemRules: (
    itemId: string,
    platformScope: PlatformScope,
    disabledForCurrentDevice: boolean,
    fileMode: number,
  ) =>
    invoke<void>("update_item_rules", {
      itemId,
      platformScope,
      disabledForCurrentDevice,
      fileMode,
    }),
  removeItem: (itemId: string) => invoke<void>("remove_item", { itemId }),
  listConflicts: () => invoke<ConflictView[]>("list_conflicts"),
  resolveDotenvConflict: (
    itemId: string,
    resolutions: KeyConflictResolution[],
  ) => invoke<void>("resolve_dotenv_conflict", { itemId, resolutions }),
  resolveFileConflict: (itemId: string, strategy: FileConflictStrategy) =>
    invoke<void>("resolve_file_conflict", { itemId, strategy }),
  listRevisions: (itemId: string) =>
    invoke<RevisionInfoView[]>("list_revisions", { itemId }),
  previewRevision: (itemId: string, rev: number) =>
    invoke<RevisionPreview>("preview_revision", { itemId, rev }),
  rollbackRevision: (itemId: string, rev: number) =>
    invoke<void>("rollback_revision", { itemId, rev }),
  listDevices: () => invoke<DeviceView[]>("list_devices"),
  revokeDevice: (deviceId: string) =>
    invoke<void>("revoke_device", { deviceId }),
  secureWipeDevice: (deleteLocalSecretFiles: boolean) =>
    invoke<void>("secure_wipe_device", { deleteLocalSecretFiles }),
  onEngineEvent: (handler: (ev: EngineEvent) => void) =>
    listen<EngineEvent>("envo://event", (event) => handler(event.payload)),
};
