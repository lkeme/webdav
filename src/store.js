import { reactive, ref, watch } from 'vue';
import { api, listen, isTauri, isPreviewMode } from './api';

// ---------------------------------------------------------------------------
// Global application store (simple reactive singleton)
// ---------------------------------------------------------------------------

export const appConfig = ref(null);
export const serverStatus = ref({
  status: 'stopped',
  host: '',
  port: 0,
  https: false,
  urls: [],
  connections: 0,
  error: null,
  startedAt: null,
});
export const startupWarning = ref(null);
export const loadingConfig = ref(true);
export const configError = ref(null);
export const connectionError = ref(null);

// Theme: 'light' | 'dark' | 'system'
export const theme = ref(localStorage.getItem('wd-theme') || 'system');
export const resolvedTheme = ref('light');
export const sidebarCollapsed = ref(localStorage.getItem('wd-sidebar') === 'collapsed');
export const closeToTrayPref = ref(true);
export const appVersion = ref('1.0.0');
export const guideSeen = ref(localStorage.getItem('wd-guide-seen') === '1');

export function markGuideSeen() {
  if (!guideSeen.value) {
    guideSeen.value = true;
    localStorage.setItem('wd-guide-seen', '1');
  }
}

if (isTauri) {
  import('@tauri-apps/api/app')
    .then((m) => m.getVersion())
    .then((v) => { if (v) appVersion.value = v; })
    .catch(() => {});
}

const mq = typeof window !== 'undefined' && window.matchMedia
  ? window.matchMedia('(prefers-color-scheme: dark)')
  : null;

function applyTheme() {
  const wanted = theme.value === 'system'
    ? (mq?.matches ? 'dark' : 'light')
    : theme.value;
  resolvedTheme.value = wanted;
  document.documentElement.classList.toggle('dark', wanted === 'dark');
  document.documentElement.style.colorScheme = wanted;
}

if (mq) {
  mq.addEventListener?.('change', () => { if (theme.value === 'system') applyTheme(); });
}

export function setTheme(value) {
  theme.value = value;
  localStorage.setItem('wd-theme', value);
  applyTheme();
}
applyTheme();

watch(sidebarCollapsed, (v) => localStorage.setItem('wd-sidebar', v ? 'collapsed' : 'expanded'));

// ---------------------------------------------------------------------------
// Data loaders
// ---------------------------------------------------------------------------

export async function loadConfig() {
  loadingConfig.value = true;
  configError.value = null;
  try {
    const [config, status, warning] = await Promise.all([api.getConfig(), api.getServerStatus(), api.getStartupWarning()]);
    appConfig.value = config;
    serverStatus.value = status;
    startupWarning.value = warning;
    connectionError.value = null;
    if (appConfig.value?.server) {
      closeToTrayPref.value = !!appConfig.value.server.closeToTray;
    }
  } catch (e) {
    const message = isTauri || isPreviewMode
      ? String(e?.message || e)
      : '请在 WebDAV 桌面应用中打开工作台。浏览器无法访问本地桌面接口。';
    if (appConfig.value) connectionError.value = message;
    else configError.value = message;
  } finally {
    loadingConfig.value = false;
  }
}

export async function refreshStatus() {
  try {
    serverStatus.value = await api.getServerStatus();
    connectionError.value = null;
  } catch (e) { connectionError.value = String(e?.message || e); }
}

export function setConfig(cfg) {
  if (cfg) {
    appConfig.value = cfg;
    closeToTrayPref.value = !!cfg.server?.closeToTray;
  }
}

export async function subscribeEvents() {
  const offs = [];
  offs.push(await listen('server-status', (ev) => {
    serverStatus.value = ev.payload;
  }));
  return () => offs.forEach((u) => { try { u(); } catch (_) {} });
}

// Live status poll as fallback (connection count changes without events)
let pollTimer = null;
export function startStatusPolling() {
  stopStatusPolling();
  pollTimer = setInterval(() => {
    if (appConfig.value) refreshStatus();
  }, 3000);
}
export function stopStatusPolling() {
  if (pollTimer) clearInterval(pollTimer);
  pollTimer = null;
}
