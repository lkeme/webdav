// Interactive in-memory preview bridge used ONLY when running outside Tauri in DEV / ?preview=1.
const nowStr = () => new Date().toISOString().replace('T', ' ').slice(0, 19);

const state = {
  config: {
    server: {
      host: '0.0.0.0',
      port: 9876,
      https: { enabled: false, certPath: '', keyPath: '' },
      maxUploadMb: 0,
      logRetentionDays: 7,
      autoStart: true,
      closeToTray: true,
      hideDotFiles: true,
      anonymous: { enabled: false, mounts: ['*'] },
      ipFilter: { enabled: false, mode: 'blacklist', entries: [] },
      auth: {
        lockoutEnabled: true,
        maxAttempts: 5,
        lockoutMinutes: 5,
        passwordPolicy: { minLength: 8, requireLetter: true, requireDigit: true },
      },
    },
    users: [
      { id: 'u1', username: 'admin', passwordHash: '$argon2id$redacted', readOnly: false, enabled: true, mounts: ['*'], createdAt: '2026-12-10 09:20:00' },
      { id: 'u2', username: 'studio_guest', passwordHash: '$argon2id$redacted', readOnly: true, enabled: true, mounts: ['m1', 'm2'], createdAt: '2026-12-12 14:15:00' },
      { id: 'u3', username: 'archive_bot', passwordHash: '$argon2id$redacted', readOnly: false, enabled: false, mounts: ['m3'], createdAt: '2026-12-14 18:05:00' },
    ],
    mounts: [
      {
        id: 'm1', name: '设计资产库', urlPath: '/design', localPath: 'C:\\Share\\DesignAssets',
        readOnly: false, enabled: true,
        permissions: { upload: true, mkcol: true, delete: true, move: true, copy: true },
        createdAt: '2026-12-10 09:25:00',
      },
      {
        id: 'm2', name: '媒体归档', urlPath: '/media', localPath: 'D:\\Media\\Studio',
        readOnly: true, enabled: true,
        permissions: { upload: false, mkcol: false, delete: false, move: false, copy: false },
        createdAt: '2026-12-11 11:10:00',
      },
      {
        id: 'm3', name: '离线备份盘', urlPath: '/backup', localPath: 'E:\\ColdBackup',
        readOnly: false, enabled: false,
        permissions: { upload: true, mkcol: true, delete: false, move: true, copy: true },
        createdAt: '2026-12-13 16:40:00',
      },
    ],
    extRules: [
      { id: 'r1', pattern: '*.tmp', action: 'hide', scope: 'global', scopeId: null, enabled: true, note: '临时缓存文件' },
      { id: 'r2', pattern: 'Thumbs.db', action: 'hide', scope: 'global', scopeId: null, enabled: true, note: 'Windows 缩略图索引' },
      { id: 'r3', pattern: '*.exe', action: 'denyWrite', scope: 'mount', scopeId: 'm1', enabled: true, note: '禁止向设计库上传可执行文件' },
      { id: 'r4', pattern: '*.psd', action: 'denyRead', scope: 'user', scopeId: 'u2', enabled: true, note: '访客仅可浏览导出图，不可下载源文件' },
    ],
  },
  status: {
    status: 'running',
    host: '0.0.0.0',
    port: 9876,
    https: false,
    urls: ['http://127.0.0.1:9876', 'http://192.168.1.24:9876'],
    connections: 3,
    error: null,
    startedAt: '2026-12-17 09:00:00',
  },
  startedAtMs: Date.now() - 1000 * 60 * 42,
  startupWarning: null,
  lockouts: [{ username: 'guest_bad', remainingSeconds: 185 }],
  logs: [
    { time: '2026-12-17 14:10:12', level: 'INFO', clientIp: '', username: '', method: '', path: '', status: 0, durationMs: 0, message: 'WebDAV 服务已在 0.0.0.0:9876 启动', kind: 'system' },
    { time: '2026-12-17 14:11:04', level: 'INFO', clientIp: '192.168.1.18', username: 'admin', method: 'PROPFIND', path: '/design/', status: 207, durationMs: 6, message: '', kind: 'access' },
    { time: '2026-12-17 14:11:42', level: 'INFO', clientIp: '192.168.1.18', username: 'admin', method: 'PUT', path: '/design/poster-v3.fig', status: 201, durationMs: 42, message: '', kind: 'access' },
    { time: '2026-12-17 14:12:19', level: 'INFO', clientIp: '192.168.1.45', username: 'studio_guest', method: 'GET', path: '/media/showreel-2026.mp4', status: 200, durationMs: 128, message: '', kind: 'access' },
    { time: '2026-12-17 14:13:05', level: 'WARN', clientIp: '192.168.1.45', username: 'studio_guest', method: 'GET', path: '/design/hero-master.psd', status: 403, durationMs: 3, message: '命中后缀规则: *.psd', kind: 'access' },
    { time: '2026-12-17 14:14:21', level: 'INFO', clientIp: '127.0.0.1', username: 'admin', method: 'MKCOL', path: '/design/2026-Q4', status: 201, durationMs: 4, message: '', kind: 'access' },
  ],
};

const clone = (v) => JSON.parse(JSON.stringify(v));

function matchPattern(pattern, filename) {
  const p = pattern.trim().toLowerCase();
  const f = filename.trim().toLowerCase();
  if (!p || !f) return false;
  if (p.startsWith('*.')) return f.endsWith(p.slice(1)) && f.length > p.length - 1;
  if (p.endsWith('*')) return f.startsWith(p.slice(0, -1));
  if (p.includes('*') || p.includes('?')) {
    const rx = new RegExp('^' + p.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.') + '$');
    return rx.test(f);
  }
  return f === p;
}

export const previewApi = {
  async getConfig() { return clone(state.config); },
  async getStartupWarning() { return state.startupWarning; },
  async dismissStartupWarning() { state.startupWarning = null; },
  async getServerStatus() { return clone(state.status); },
  async getStats() {
    const history = Array.from({ length: 24 }, (_, idx) => {
      const reads = idx % 3 === 0 ? 4 + (idx % 5) : 1 + (idx % 4);
      const writes = idx % 4 === 0 ? 2 : idx % 7 === 0 ? 1 : 0;
      const errors = idx === 18 ? 1 : 0;
      return { bucketEpoch: idx, label: `14:${String(idx).padStart(2, '0')}:00`, reads, writes, errors };
    });
    return {
      totalRequests: 1482,
      readRequests: 1219,
      writeRequests: 246,
      errorRequests: 17,
      authFailures: 3,
      bytesRead: 1524629504,
      bytesWritten: 398458880,
      readBps: state.status.status === 'running' ? 12845056 : 0,
      writeBps: state.status.status === 'running' ? 3670016 : 0,
      uptimeSeconds: state.status.status === 'running' ? Math.floor((Date.now() - state.startedAtMs) / 1000) : 0,
      connections: state.status.status === 'running' ? state.status.connections : 0,
      activeUsers: state.config.users.filter((u) => u.enabled).length,
      activeMounts: state.config.mounts.filter((m) => m.enabled).length,
      activeRules: state.config.extRules.filter((r) => r.enabled).length,
      activityHistory: history,
      mountHits: { m1: 942, m2: 518, m3: 22 },
    };
  },
  async startServer() {
    state.status = {
      status: 'running',
      host: state.config.server.host,
      port: state.config.server.port,
      https: state.config.server.https.enabled,
      urls: [
        `${state.config.server.https.enabled ? 'https' : 'http'}://127.0.0.1:${state.config.server.port}`,
        `${state.config.server.https.enabled ? 'https' : 'http'}://192.168.1.24:${state.config.server.port}`,
      ],
      connections: 2,
      error: null,
      startedAt: nowStr(),
    };
    state.startedAtMs = Date.now();
    return clone(state.status);
  },
  async stopServer() {
    state.status = { status: 'stopped', host: '', port: 0, https: false, urls: [], connections: 0, error: null, startedAt: null };
    return clone(state.status);
  },
  async restartServer() {
    await this.stopServer();
    return this.startServer();
  },
  async saveSettings(settings) {
    state.config.server = clone(settings);
    return clone(state.config);
  },
  async listInterfaces() {
    return [
      { name: '本机回环', address: '127.0.0.1', kind: 'loopback' },
      { name: 'WLAN (Wi-Fi 6)', address: '192.168.1.24', kind: 'ipv4' },
      { name: '以太网 (Realtek GbE)', address: '10.10.0.12', kind: 'ipv4' },
      { name: '全部网卡', address: '0.0.0.0', kind: 'all' },
    ];
  },
  async pickFolder() { return 'C:\\Share\\Projects'; },
  async testMountPath(path) {
    if (!path || path.includes('ColdBackup')) {
      return { path, exists: false, isDir: false, writable: false, message: '目录不存在或磁盘未连接' };
    }
    return { path, exists: true, isDir: true, writable: true, message: '目录可用且可写' };
  },
  async getMountsHealth() {
    return [
      { id: 'm1', exists: true, isDir: true, writable: true, freeBytes: 184 * 1024 ** 3, totalBytes: 512 * 1024 ** 3, message: '目录可用且可写' },
      { id: 'm2', exists: true, isDir: true, writable: false, freeBytes: 620 * 1024 ** 3, totalBytes: 2048 * 1024 ** 3, message: '文件夹只读' },
      { id: 'm3', exists: false, isDir: false, writable: false, freeBytes: null, totalBytes: null, message: '目录不存在' },
    ];
  },
  async previewMountDir(mountId) {
    const entries = [
      { name: '2026-Q4', isDir: true, size: 0, modified: '2026-12-17 14:14', listVisible: true, canRead: true, canWrite: true, ruleReason: null },
      { name: 'Brand-Guidelines.pdf', isDir: false, size: 14820410, modified: '2026-12-16 18:20', listVisible: true, canRead: true, canWrite: true, ruleReason: null },
      { name: 'hero-master.psd', isDir: false, size: 84210040, modified: '2026-12-15 11:05', listVisible: true, canRead: true, canWrite: true, ruleReason: null },
      { name: 'Thumbs.db', isDir: false, size: 24576, modified: '2026-12-14 09:12', listVisible: false, canRead: false, canWrite: false, ruleReason: '规则: 隐藏 (404)' },
      { name: 'draft-export.tmp', isDir: false, size: 4096, modified: '2026-12-17 10:02', listVisible: false, canRead: false, canWrite: false, ruleReason: '规则: 隐藏 (404)' },
      { name: 'setup-plugin.exe', isDir: false, size: 1924000, modified: '2026-12-11 16:45', listVisible: true, canRead: true, canWrite: false, ruleReason: '规则: 禁止写入 (403)' },
    ];
    return { mountId, subpath: '', totalItems: entries.length, truncated: false, entries };
  },
  async openLocalFolder() { return; },
  async testPattern(pattern, filename) { return matchPattern(pattern, filename); },
  async evaluateRulesPreview(filename, mountId, userId) {
    const matched = state.config.extRules.filter((r) => {
      if (!r.enabled) return false;
      if (r.scope === 'mount' && r.scopeId !== mountId) return false;
      if (r.scope === 'user' && r.scopeId !== userId) return false;
      return matchPattern(r.pattern, filename);
    });
    const hiddenByDotRule = state.config.server.hideDotFiles && filename.trim().startsWith('.');
    const listVisible = !hiddenByDotRule && !matched.some((r) => r.action === 'hide' || r.action === 'denyAll');
    const canRead = !hiddenByDotRule && !matched.some((r) => ['hide', 'denyRead', 'denyAll'].includes(r.action));
    const canWrite = !hiddenByDotRule && !matched.some((r) => ['hide', 'denyWrite', 'denyAll'].includes(r.action));
    return {
      filename,
      hiddenByDotRule,
      listVisible,
      canRead,
      canWrite,
      httpStatusRead: hiddenByDotRule || matched.some((r) => r.action === 'hide') ? 404 : !canRead ? 403 : 200,
      httpStatusWrite: !canWrite ? 403 : 201,
      matchedRules: matched.map(({ id, pattern, action, scope, scopeId }) => ({ id, pattern, action, scope, scopeId })),
    };
  },
  async getTemplates() {
    return [
      { id: 'temp', name: '临时文件', description: '隐藏常见的临时文件与缓存文件', patterns: ['*.tmp', '*.temp', '*.bak', '*.swp', '~$*', '*.part'], action: 'hide' },
      { id: 'system', name: '系统文件', description: '隐藏 Windows / macOS 系统自动生成的文件', patterns: ['Thumbs.db', 'desktop.ini', '.DS_Store', '*.lnk'], action: 'hide' },
      { id: 'backup', name: '备份文件', description: '隐藏备份与日志类文件', patterns: ['*.log', '*.old', '*.orig', '*.backup'], action: 'hide' },
      { id: 'executable', name: '可执行文件（禁止写入）', description: '禁止通过 WebDAV 上传可执行文件', patterns: ['*.exe', '*.dll', '*.bat', '*.cmd', '*.ps1', '*.msi'], action: 'denyWrite' },
    ];
  },
  async addUser(args) {
    state.config.users.push({ id: `u${Date.now()}`, username: args.username, passwordHash: 'x', readOnly: args.readOnly, enabled: args.enabled ?? true, mounts: args.mounts ?? ['*'], createdAt: nowStr() });
    return clone(state.config);
  },
  async updateUser(args) {
    const u = state.config.users.find((x) => x.id === args.id);
    if (u) Object.assign(u, { username: args.username, readOnly: args.readOnly, enabled: args.enabled, mounts: args.mounts ?? u.mounts });
    return clone(state.config);
  },
  async deleteUser(id) {
    state.config.users = state.config.users.filter((u) => u.id !== id);
    return clone(state.config);
  },
  async setUserPassword() { return clone(state.config); },
  async getLockouts() { return clone(state.lockouts); },
  async unlockUser(username) {
    state.lockouts = state.lockouts.filter((l) => l.username !== username);
    return true;
  },
  async addMount(args) {
    state.config.mounts.push({ id: `m${Date.now()}`, ...args, createdAt: nowStr() });
    return clone(state.config);
  },
  async updateMount(args) {
    const m = state.config.mounts.find((x) => x.id === args.id);
    if (m) Object.assign(m, args);
    return clone(state.config);
  },
  async deleteMount(id) {
    state.config.mounts = state.config.mounts.filter((m) => m.id !== id);
    return clone(state.config);
  },
  async toggleMount(id, enabled) {
    const m = state.config.mounts.find((x) => x.id === id);
    if (m) m.enabled = enabled;
    return clone(state.config);
  },
  async addRule(args) {
    state.config.extRules.push({ id: `r${Date.now()}`, ...args });
    return clone(state.config);
  },
  async updateRule(args) {
    const r = state.config.extRules.find((x) => x.id === args.id);
    if (r) Object.assign(r, args);
    return clone(state.config);
  },
  async deleteRule(id) {
    state.config.extRules = state.config.extRules.filter((r) => r.id !== id);
    return clone(state.config);
  },
  async toggleRule(id, enabled) {
    const r = state.config.extRules.find((x) => x.id === id);
    if (r) r.enabled = enabled;
    return clone(state.config);
  },
  async addRuleFromTemplate(templateId, scope, scopeId) {
    const tpls = await this.getTemplates();
    const t = tpls.find((x) => x.id === templateId);
    if (t) {
      for (const p of t.patterns) {
        if (!state.config.extRules.some((r) => r.pattern.toLowerCase() === p.toLowerCase() && r.scope === scope && r.scopeId === scopeId)) {
          state.config.extRules.push({ id: `r${Date.now()}-${p}`, pattern: p, action: t.action, scope, scopeId: scopeId ?? null, enabled: true, note: `模板: ${t.name}` });
        }
      }
    }
    return clone(state.config);
  },
  async exportConfig() { return 'webdav-server-config.json'; },
  async importConfig() { return clone(state.config); },
  async exportLogs() { return 'webdav-server-logs.txt'; },
  async exportDiagnostics() { return 'webdav-server-diagnostics.zip'; },
  async openLogDir() {},
  async openConfigDir() {},
  async getLogs() { return clone(state.logs); },
  async clearLogs() { state.logs = []; return; },
  async generateSelfSigned(_dir, hosts) { return { certPath: 'C:\\Users\\Demo\\AppData\\Roaming\\WebDAVServer\\certs\\cert.pem', keyPath: 'C:\\Users\\Demo\\AppData\\Roaming\\WebDAVServer\\certs\\key.pem', hosts }; },
  async validateTlsFiles() { return; },
};
