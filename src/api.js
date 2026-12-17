import { invoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { previewApi } from './lib/previewMock';

export const isTauri = typeof window !== 'undefined' && !!window.__TAURI_INTERNALS__;
const usePreviewMock =
  !isTauri &&
  typeof window !== 'undefined' &&
  (import.meta.env.DEV || new URLSearchParams(window.location.search).has('preview'));

export { invoke };

export async function listen(event, handler) {
  if (isTauri) return tauriListen(event, handler);
  return () => {};
}

const realApi = {
  getConfig: () => invoke('get_config'),
  getStartupWarning: () => invoke('get_startup_warning'),
  dismissStartupWarning: () => invoke('dismiss_startup_warning'),
  getServerStatus: () => invoke('get_server_status'),
  getStats: () => invoke('get_stats'),
  startServer: (settings) => invoke('start_server', { settings: settings ?? null }),
  stopServer: () => invoke('stop_server'),
  restartServer: () => invoke('restart_server'),
  saveSettings: (settings) => invoke('save_settings', { settings }),
  listInterfaces: () => invoke('list_interfaces'),
  pickFolder: () => invoke('pick_folder'),
  testMountPath: (path) => invoke('test_mount_path', { path }),
  getMountsHealth: () => invoke('get_mounts_health'),
  previewMountDir: (mountId, subpath, userId) =>
    invoke('preview_mount_dir', { mountId, subpath: subpath ?? null, userId: userId ?? null }),
  openLocalFolder: (path) => invoke('open_local_folder', { path }),
  testPattern: (pattern, filename) => invoke('test_pattern', { args: { pattern, filename } }),
  evaluateRulesPreview: (filename, mountId, userId) =>
    invoke('evaluate_rules_preview', { filename, mountId: mountId ?? null, userId: userId ?? null }),
  getTemplates: () => invoke('get_templates'),

  addUser: (args) => invoke('add_user', { args }),
  updateUser: (args) => invoke('update_user', { args }),
  deleteUser: (id) => invoke('delete_user', { id }),
  setUserPassword: (id, password) => invoke('set_user_password', { args: { id, password } }),
  getLockouts: () => invoke('get_lockouts'),
  unlockUser: (username) => invoke('unlock_user', { username }),

  addMount: (args) => invoke('add_mount', { args }),
  updateMount: (args) => invoke('update_mount', { args }),
  deleteMount: (id) => invoke('delete_mount', { id }),
  toggleMount: (id, enabled) => invoke('toggle_mount', { id, enabled }),

  addRule: (args) => invoke('add_rule', { args }),
  updateRule: (args) => invoke('update_rule', { args }),
  deleteRule: (id) => invoke('delete_rule', { id }),
  toggleRule: (id, enabled) => invoke('toggle_rule', { id, enabled }),
  addRuleFromTemplate: (templateId, scope, scopeId) =>
    invoke('add_rule_from_template', { args: { templateId, scope, scopeId } }),

  exportConfig: () => invoke('export_config'),
  importConfig: () => invoke('import_config'),
  exportLogs: () => invoke('export_logs'),
  exportDiagnostics: () => invoke('export_diagnostics'),
  openLogDir: () => invoke('open_log_dir'),
  openConfigDir: () => invoke('open_config_dir'),
  getLogs: (filter) => invoke('get_logs', { filter: filter ?? null }),
  clearLogs: () => invoke('clear_logs'),

  generateSelfSigned: (dir, hostnames) =>
    invoke('generate_self_signed_cert', { dir: dir ?? null, hostnames }),
  validateTlsFiles: (certPath, keyPath) => invoke('validate_tls_files', { certPath, keyPath }),
};

export const api = usePreviewMock ? previewApi : realApi;
export const isPreviewMode = usePreviewMock;
