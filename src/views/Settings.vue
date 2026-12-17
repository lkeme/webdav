<script setup>
import { ref, reactive, computed, watch, onMounted, onBeforeUnmount, nextTick } from 'vue';
import { toast } from 'vue-sonner';
import { useRoute, useRouter, onBeforeRouteLeave } from 'vue-router';
import {
  Server, Globe, Lock, ShieldAlert, KeyRound, FileCog, Download, Upload,
  FolderOpen, Save, RotateCcw, CircleCheck, CircleX, Loader2, Info,
  Sparkles, RefreshCw, Network, ShieldCheck, Clock, HardDrive, Settings2,
} from '@lucide/vue';
import { api } from '@/api';
import { appConfig, serverStatus, setConfig, appVersion } from '@/store';
import { cn } from '@/lib/utils';
import BrandLogo from '@/components/BrandLogo.vue';
import Button from '@/components/ui/Button.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import Checkbox from '@/components/ui/Checkbox.vue';
import Badge from '@/components/ui/Badge.vue';
import Select from '@/components/ui/Select.vue';
import DialogRoot from '@/components/ui/DialogRoot.vue';
import DialogOverlay from '@/components/ui/DialogOverlay.vue';
import DialogContent from '@/components/ui/DialogContent.vue';
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue';
import { inputClass, textareaClass } from '@/lib/cn';

const emit = defineEmits(['config-changed']);

const tabs = [
  { key: 'network', label: '网络与 HTTPS', icon: Network },
  { key: 'security', label: '访问安全', icon: ShieldCheck },
  { key: 'behavior', label: '行为与存储', icon: Settings2 },
  { key: 'config', label: '配置备份', icon: FileCog },
];

const route = useRoute();
const router = useRouter();
const activeTab = computed({
  get: () => (tabs.some((t) => t.key === route.query.tab) ? route.query.tab : 'network'),
  set: (tab) => router.replace({ query: { ...route.query, tab } }),
});

const form = reactive({
  host: '0.0.0.0',
  port: 9876,
  https: { enabled: false, certPath: '', keyPath: '' },
  maxUploadMb: 0,
  logRetentionDays: 7,
  autoStart: false,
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
});

const interfaces = ref([]);
const ipText = ref('');
const tlsCheck = ref({ checking: false, ok: null, message: '' });
const certDialog = ref(false);
const certHosts = ref('localhost, 127.0.0.1');
const generating = ref(false);
const saving = ref(false);
const saved = ref(false);
const restartNeeded = ref(false);
const restarting = ref(false);
const saveError = ref('');
const dirty = ref(false);
const leaveDialog = ref(false);
const initializing = ref(true);
const confirmImport = ref(false);
const importing = ref(false);

let savedAt = 0;
let leaveResolve;
let formReady = false;

function finishLeave(leave) { leaveDialog.value = false; leaveResolve?.(leave); leaveResolve = null; }
onBeforeRouteLeave(() => {
  if (!dirty.value) return true;
  leaveDialog.value = true;
  return new Promise((resolve) => { leaveResolve = resolve; });
});
function beforeUnload(event) { if (dirty.value) { event.preventDefault(); event.returnValue = ''; } }
onMounted(() => window.addEventListener('beforeunload', beforeUnload));
onBeforeUnmount(() => { window.removeEventListener('beforeunload', beforeUnload); leaveResolve?.(false); });

const isRunning = computed(() => serverStatus.value.status === 'running');
const serverPort = computed(() => Number(form.port) || 9876);

function loadForm(cfg) {
  if (!cfg?.server) return;
  formReady = false;
  const s = cfg.server;
  form.host = s.host;
  form.port = s.port;
  form.https = { ...s.https };
  form.maxUploadMb = s.maxUploadMb;
  form.logRetentionDays = s.logRetentionDays;
  form.autoStart = s.autoStart;
  form.closeToTray = s.closeToTray;
  form.hideDotFiles = s.hideDotFiles;
  form.anonymous = { enabled: s.anonymous.enabled, mounts: [...(s.anonymous.mounts || ['*'])] };
  form.ipFilter = { enabled: s.ipFilter.enabled, mode: s.ipFilter.mode, entries: [...(s.ipFilter.entries || [])] };
  form.auth = {
    lockoutEnabled: s.auth.lockoutEnabled,
    maxAttempts: s.auth.maxAttempts,
    lockoutMinutes: s.auth.lockoutMinutes,
    passwordPolicy: { ...s.auth.passwordPolicy },
  };
  ipText.value = form.ipFilter.entries.join('\n');
  dirty.value = false;
  initializing.value = false;
  nextTick(() => { formReady = true; });
}

watch(() => appConfig.value, (cfg) => { if (cfg) loadForm(cfg); }, { immediate: true });
watch(form, () => { if (formReady && !initializing.value) dirty.value = true; }, { deep: true });
watch(ipText, () => { if (formReady && !initializing.value) dirty.value = true; });

onMounted(async () => {
  try {
    interfaces.value = await api.listInterfaces();
    const lanIps = interfaces.value
      .filter((i) => i.kind === 'ipv4')
      .map((i) => i.address);
    if (lanIps.length) {
      certHosts.value = ['localhost', '127.0.0.1', ...lanIps].join(', ');
    }
  } catch (_) {}
});

const hostOptions = computed(() => {
  const map = new Map();
  map.set('0.0.0.0', { value: '0.0.0.0', label: '0.0.0.0', hint: '所有网卡（局域网设备可访问）' });
  map.set('127.0.0.1', { value: '127.0.0.1', label: '127.0.0.1', hint: '仅本机回环访问' });
  for (const i of interfaces.value) {
    if (i.kind === 'all' || map.has(i.address)) continue;
    map.set(i.address, { value: i.address, label: i.address, hint: i.name });
  }
  if (!map.has(form.host)) {
    map.set(form.host, { value: form.host, label: form.host, hint: '自定义地址' });
  }
  return [...map.values()];
});

const ipLines = computed(() => ipText.value.split(/\r?\n/).map((s) => s.trim()).filter(Boolean));
function applyIpText() { form.ipFilter.entries = ipLines.value; }

async function pickCertFile(target) {
  try {
    const { open } = await import('@tauri-apps/plugin-dialog');
    const selected = await open({
      multiple: false,
      filters: [{ name: 'Certificate / Key', extensions: ['pem', 'crt', 'key', 'cer'] }],
    });
    if (typeof selected === 'string' && selected) {
      form.https[target] = selected;
      await checkTls();
    }
  } catch (e) {
    toast.error('打开文件选择框失败', { description: String(e?.message || e) });
  }
}

async function checkTls() {
  if (!form.https.certPath || !form.https.keyPath) {
    tlsCheck.value = { checking: false, ok: null, message: '' };
    return;
  }
  tlsCheck.value = { checking: true, ok: null, message: '正在校验证书…' };
  try {
    await api.validateTlsFiles(form.https.certPath, form.https.keyPath);
    tlsCheck.value = { checking: false, ok: true, message: '证书与私钥匹配且有效' };
  } catch (e) {
    tlsCheck.value = { checking: false, ok: false, message: String(e?.message || e).replace(/^Error:\s*/, '') };
  }
}

async function generateCert() {
  if (generating.value) return;
  generating.value = true;
  try {
    const hosts = certHosts.value.split(/[,\s]+/).map((s) => s.trim()).filter(Boolean);
    const res = await api.generateSelfSigned(null, hosts);
    form.https.certPath = res.certPath;
    form.https.keyPath = res.keyPath;
    form.https.enabled = true;
    tlsCheck.value = { checking: false, ok: true, message: '已生成自签名证书' };
    certDialog.value = false;
    toast.success('自签名证书已生成', { description: res.certPath });
  } catch (e) {
    toast.error('生成证书失败', { description: String(e?.message || e) });
  } finally {
    generating.value = false;
  }
}

function buildSettings() {
  applyIpText();
  return {
    host: form.host.trim(),
    port: Number(form.port),
    https: { ...form.https },
    maxUploadMb: Number(form.maxUploadMb),
    logRetentionDays: Number(form.logRetentionDays),
    autoStart: form.autoStart,
    closeToTray: form.closeToTray,
    hideDotFiles: form.hideDotFiles,
    anonymous: { enabled: form.anonymous.enabled, mounts: [...form.anonymous.mounts] },
    ipFilter: { enabled: form.ipFilter.enabled, mode: form.ipFilter.mode, entries: [...form.ipFilter.entries] },
    auth: {
      lockoutEnabled: form.auth.lockoutEnabled,
      maxAttempts: Number(form.auth.maxAttempts),
      lockoutMinutes: Number(form.auth.lockoutMinutes),
      passwordPolicy: {
        minLength: Number(form.auth.passwordPolicy.minLength),
        requireLetter: form.auth.passwordPolicy.requireLetter,
        requireDigit: form.auth.passwordPolicy.requireDigit,
      },
    },
  };
}

async function save() {
  if (!Number.isInteger(Number(form.port)) || Number(form.port) < 1 || Number(form.port) > 65535) {
    toast.warning('端口必须在 1–65535 之间');
    return;
  }
  if (saving.value) return;
  saving.value = true;
  saveError.value = '';
  try {
    const cfg = await api.saveSettings(buildSettings());
    setConfig(cfg);
    emit('config-changed', cfg);
    dirty.value = false;
    saved.value = true;
    restartNeeded.value = isRunning.value;
    savedAt = Date.now();
    setTimeout(() => { if (Date.now() - savedAt >= 2400) saved.value = false; }, 2500);
    toast.success('设置已保存', { description: isRunning.value ? '部分网络设置需重启服务后生效' : undefined });
  } catch (e) {
    saveError.value = String(e?.message || e).replace(/^Error:\s*/, '');
    toast.error('保存失败', { description: saveError.value });
  } finally {
    saving.value = false;
  }
}

async function restartNow() {
  if (restarting.value) return;
  restarting.value = true;
  try {
    serverStatus.value = await api.restartServer();
    toast.success('服务已重启');
    restartNeeded.value = false;
  } catch (e) {
    toast.error('重启失败', { description: String(e?.message || e) });
  } finally { restarting.value = false; }
}

async function exportConfig() {
  try {
    const p = await api.exportConfig();
    if (p) toast.success('配置已导出', { description: p });
  } catch (e) { toast.error('导出失败', { description: String(e?.message || e) }); }
}

async function doImport() {
  importing.value = true;
  try {
    const cfg = await api.importConfig();
    setConfig(cfg);
    emit('config-changed', cfg);
    loadForm(cfg);
    confirmImport.value = false;
    toast.success('配置已导入');
  } catch (e) {
    toast.error('导入失败', { description: String(e?.message || e).replace(/^Error:\s*/, '') });
  } finally { importing.value = false; }
}

async function openConfigDir() {
  try { await api.openConfigDir(); }
  catch (e) { toast.error(String(e?.message || e)); }
}

function toggleAnonMount(id, checked) {
  if (id === '*') { form.anonymous.mounts = checked ? ['*'] : []; return; }
  const set = new Set(form.anonymous.mounts.filter((x) => x !== '*'));
  if (checked) set.add(id); else set.delete(id);
  form.anonymous.mounts = [...set];
}

const mountsForAnon = computed(() => appConfig.value?.mounts || []);
</script>

<template>
  <div class="flex h-full min-h-0 flex-col">
    <!-- Top Bar -->
    <div class="shrink-0 border-b border-border bg-card/65 px-5 py-5 backdrop-blur-md sm:px-8">
      <div class="mx-auto flex max-w-[1120px] flex-wrap items-end justify-between gap-3">
        <div>
          <span class="mono text-[11px] font-semibold tracking-[0.16em] text-primary uppercase">Preferences</span>
          <h1 class="mt-0.5 text-[24px] font-semibold tracking-tight">偏好设置</h1>
          <p class="mt-0.5 text-[13px] text-muted-foreground">配置网络监听、HTTPS 加密、安全策略及本地配置迁移。</p>
        </div>
        <div class="flex items-center gap-2.5">
          <span v-if="dirty" class="inline-flex items-center gap-1.5 rounded-full bg-warning/10 px-2.5 py-1 text-[12px] font-medium text-warning">
            <span class="size-1.5 rounded-full bg-warning"></span>有未保存的修改
          </span>
          <Button v-if="dirty" variant="ghost" size="sm" @click="loadForm(appConfig)"><RotateCcw class="size-3.5" />撤销</Button>
          <Button :loading="saving" :disabled="!dirty && !saving" @click="save">
            <component :is="saved ? CircleCheck : Save" class="size-3.5" />{{ saved ? '已保存' : '保存更改' }}
          </Button>
        </div>
      </div>
    </div>

    <div class="min-h-0 flex-1 overflow-hidden">
      <div class="mx-auto flex h-full max-w-[1120px] flex-col gap-6 px-5 py-6 sm:px-8 md:flex-row">
        <!-- Sidebar Tabs -->
        <nav class="hidden w-[184px] shrink-0 flex-col gap-1 md:flex" aria-label="设置分类">
          <button
            v-for="t in tabs"
            :key="t.key"
            :class="cn(
              'flex h-10 items-center gap-2.5 rounded-xl px-3 text-left text-[13.5px] font-medium transition-all',
              activeTab === t.key ? 'bg-accent text-accent-foreground shadow-2xs' : 'text-muted-foreground hover:bg-secondary/65 hover:text-foreground'
            )"
            @click="activeTab = t.key"
          >
            <component :is="t.icon" class="size-4" />{{ t.label }}
          </button>
        </nav>

        <!-- Mobile Tabs -->
        <div class="inline-flex flex-wrap gap-1 self-start rounded-xl bg-secondary/80 p-1 text-[13px] md:hidden">
          <button
            v-for="t in tabs"
            :key="t.key"
            :class="cn('inline-flex items-center gap-1.5 rounded-lg px-2.5 py-1.5 font-medium transition-all', activeTab === t.key ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground')"
            @click="activeTab = t.key"
          ><component :is="t.icon" class="size-3.5" />{{ t.label }}</button>
        </div>

        <!-- Scrollable Settings Canvas -->
        <div class="scroll-area min-w-0 flex-1 space-y-5 pb-10">
          <div v-if="saveError" role="alert" class="rounded-xl border border-destructive/25 bg-destructive/10 px-4 py-3 text-[13px] text-destructive">
            {{ saveError }}
          </div>

          <!-- Network & HTTPS -->
          <template v-if="activeTab === 'network'">
            <section class="surface-card overflow-hidden">
              <div class="flex items-center justify-between border-b border-border px-5 py-4">
                <div class="flex items-center gap-2.5">
                  <Server class="size-4 text-primary" />
                  <h2 class="text-[15px] font-semibold">网络监听</h2>
                </div>
                <Badge :variant="isRunning ? 'success' : 'neutral'">{{ isRunning ? '运行中' : '未运行' }}</Badge>
              </div>
              <div class="space-y-4 p-5">
                <div class="grid grid-cols-1 gap-4 sm:grid-cols-[1fr_140px]">
                  <div class="flex flex-col gap-1.5">
                    <Label>绑定网卡 / IP</Label>
                    <Select aria-label="监听地址" v-model="form.host" :options="hostOptions" searchable placeholder="选择网卡或输入 IP" />
                    <div class="text-[12px] text-muted-foreground">0.0.0.0 允许局域网其他设备连接；127.0.0.1 仅限本机</div>
                  </div>
                  <div class="flex flex-col gap-1.5">
                    <Label for="set-port">服务端口</Label>
                    <Input id="set-port" v-model="form.port" type="number" :class="cn(inputClass, 'font-mono tabular')" min="1" max="65535" />
                    <div class="text-[12px] text-muted-foreground">1–65535，默认 9876</div>
                  </div>
                </div>

                <!-- Detected NIC Quick Chips -->
                <div v-if="interfaces.length" class="space-y-1.5">
                  <div class="text-[12px] font-medium text-muted-foreground">本机检测到的网络接口（点击快速填入）：</div>
                  <div class="flex flex-wrap gap-1.5">
                    <button
                      v-for="iface in interfaces"
                      :key="iface.address + iface.name"
                      type="button"
                      class="inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[12px] transition-colors"
                      :class="form.host === iface.address ? 'border-primary bg-accent text-primary font-medium' : 'border-border bg-secondary/40 text-muted-foreground hover:text-foreground'"
                      @click="form.host = iface.address"
                    >
                      <span class="mono">{{ iface.address }}</span>
                      <span class="opacity-70">{{ iface.name }}</span>
                    </button>
                  </div>
                </div>

                <div class="flex flex-wrap items-center gap-2 rounded-xl border border-border bg-secondary/35 px-3.5 py-2.5 text-[13px] text-muted-foreground">
                  <Globe class="size-4 shrink-0 text-primary" />
                  <span>地址预览：</span>
                  <code class="mono font-medium text-foreground">
                    {{ form.https.enabled ? 'https' : 'http' }}://{{ form.host === '0.0.0.0' ? '127.0.0.1' : form.host }}:{{ serverPort }}
                  </code>
                </div>
              </div>
            </section>

            <section class="surface-card overflow-hidden">
              <div class="flex items-center justify-between border-b border-border px-5 py-4">
                <div class="flex items-center gap-2.5">
                  <Lock class="size-4 text-primary" />
                  <div>
                    <h2 class="text-[15px] font-semibold">HTTPS / TLS 加密传输</h2>
                  </div>
                </div>
                <Switch aria-label="启用 HTTPS" v-model="form.https.enabled" />
              </div>

              <div v-if="form.https.enabled" class="space-y-4 p-5">
                <div class="grid grid-cols-1 gap-4 lg:grid-cols-2">
                  <div class="flex flex-col gap-1.5">
                    <Label>证书文件（PEM）</Label>
                    <div class="flex gap-2">
                      <Input aria-label="证书文件路径" v-model="form.https.certPath" :class="cn(inputClass, 'font-mono text-[13px]')" placeholder="cert.pem" @change="checkTls" />
                      <Button variant="outline" type="button" aria-label="选择证书文件" @click="pickCertFile('certPath')"><FolderOpen class="size-3.5" /></Button>
                    </div>
                  </div>
                  <div class="flex flex-col gap-1.5">
                    <Label>私钥文件（PEM）</Label>
                    <div class="flex gap-2">
                      <Input aria-label="私钥文件路径" v-model="form.https.keyPath" :class="cn(inputClass, 'font-mono text-[13px]')" placeholder="key.pem" @change="checkTls" />
                      <Button variant="outline" type="button" aria-label="选择私钥文件" @click="pickCertFile('keyPath')"><FolderOpen class="size-3.5" /></Button>
                    </div>
                  </div>
                </div>
                <div class="flex flex-wrap items-center gap-3">
                  <Button variant="outline" size="sm" @click="certDialog = true"><Sparkles class="size-3.5" />一键生成自签名证书</Button>
                  <span
                    v-if="tlsCheck.message"
                    :class="cn('flex items-center gap-1.5 text-[13px]', tlsCheck.ok === true ? 'text-success' : tlsCheck.ok === false ? 'text-destructive' : 'text-muted-foreground')"
                  >
                    <Loader2 v-if="tlsCheck.checking" class="size-3.5 animate-spin" />
                    <component :is="tlsCheck.ok === false ? CircleX : CircleCheck" v-else-if="tlsCheck.ok !== null" class="size-3.5" />
                    {{ tlsCheck.message }}
                  </span>
                </div>
              </div>
              <div v-else class="px-5 py-4 text-[13px] text-muted-foreground">
                当前使用 HTTP 明文传输。在公共 Wi-Fi 或需要 Windows 资源管理器直接映射时，建议开启 HTTPS。
              </div>
            </section>
          </template>

          <!-- Security -->
          <template v-if="activeTab === 'security'">
            <section class="surface-card overflow-hidden">
              <div class="flex items-center justify-between border-b border-border px-5 py-4">
                <div class="flex items-center gap-2.5"><KeyRound class="size-4 text-primary" /><h2 class="text-[15px] font-semibold">匿名只读访问</h2></div>
                <Switch aria-label="启用匿名访问" v-model="form.anonymous.enabled" />
              </div>
              <div class="p-5">
                <p class="text-[13px] text-muted-foreground">开启后，未输入账号密码的客户端可只读浏览勾选的目录。</p>
                <div v-if="form.anonymous.enabled" class="mt-3 space-y-2 rounded-xl border border-border bg-secondary/25 p-3.5">
                  <label class="flex cursor-pointer items-center gap-2 text-[13.5px]">
                    <Checkbox :model-value="form.anonymous.mounts.includes('*')" @change="(v) => toggleAnonMount('*', v)" />
                    <span class="font-medium">允许访问全部目录</span>
                  </label>
                  <div v-if="mountsForAnon.length" class="grid grid-cols-1 gap-1.5 border-t border-border/60 pt-2 sm:grid-cols-2">
                    <label v-for="m in mountsForAnon" :key="m.id" class="flex cursor-pointer items-center gap-2 rounded-lg px-1.5 py-1 text-[13px] hover:bg-secondary/60">
                      <Checkbox :model-value="form.anonymous.mounts.includes('*') || form.anonymous.mounts.includes(m.id)" @change="(v) => toggleAnonMount(m.id, v)" />
                      <span class="truncate">{{ m.name || m.urlPath }}</span>
                    </label>
                  </div>
                </div>
              </div>
            </section>

            <section class="surface-card overflow-hidden">
              <div class="flex items-center justify-between border-b border-border px-5 py-4">
                <div class="flex items-center gap-2.5"><ShieldAlert class="size-4 text-primary" /><h2 class="text-[15px] font-semibold">IP 黑白名单</h2></div>
                <Switch aria-label="启用 IP 过滤" v-model="form.ipFilter.enabled" />
              </div>
              <div v-if="form.ipFilter.enabled" class="space-y-3 p-5">
                <div class="inline-flex rounded-xl bg-secondary/80 p-1 text-[13px]">
                  <button
                    type="button"
                    :class="cn('rounded-lg px-3 py-1 font-medium transition-all', form.ipFilter.mode === 'blacklist' ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground')"
                    @click="form.ipFilter.mode = 'blacklist'"
                  >黑名单（拒绝列表 IP）</button>
                  <button
                    type="button"
                    :class="cn('rounded-lg px-3 py-1 font-medium transition-all', form.ipFilter.mode === 'whitelist' ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground')"
                    @click="form.ipFilter.mode = 'whitelist'"
                  >白名单（仅允许列表 IP）</button>
                </div>
                <div class="flex flex-col gap-1.5">
                  <Label>IP / CIDR 网段（每行一条）</Label>
                  <textarea aria-label="IP 列表" v-model="ipText" :class="cn(textareaClass, 'font-mono text-[13px] min-h-[104px]')" placeholder="192.168.1.100&#10;192.168.1.0/24" spellcheck="false"></textarea>
                  <div class="text-[12px] text-muted-foreground">已配置 {{ ipLines.length }} 条规则</div>
                </div>
              </div>
              <div v-else class="px-5 py-4 text-[13px] text-muted-foreground">未开启 IP 过滤，所有能够连通监听端口的客户端均可发起认证。</div>
            </section>

            <section class="surface-card overflow-hidden">
              <div class="flex items-center justify-between border-b border-border px-5 py-4">
                <div class="flex items-center gap-2.5"><KeyRound class="size-4 text-primary" /><h2 class="text-[15px] font-semibold">防爆破锁定与密码策略</h2></div>
                <Switch aria-label="启用登录失败锁定" v-model="form.auth.lockoutEnabled" />
              </div>
              <div class="space-y-4 p-5">
                <div v-if="form.auth.lockoutEnabled" class="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  <div class="flex flex-col gap-1.5">
                    <Label>连续失败触发阈值</Label>
                    <Input aria-label="最大登录失败次数" v-model="form.auth.maxAttempts" type="number" :class="cn(inputClass, 'tabular')" min="1" max="100" />
                  </div>
                  <div class="flex flex-col gap-1.5">
                    <Label>临时锁定时长（分钟）</Label>
                    <Input aria-label="锁定时长" v-model="form.auth.lockoutMinutes" type="number" :class="cn(inputClass, 'tabular')" min="1" max="1440" />
                  </div>
                </div>
                <div class="border-t border-border/70 pt-4 space-y-3">
                  <div class="flex items-center justify-between gap-4">
                    <div>
                      <div class="text-[13.5px] font-medium">新密码最小长度</div>
                      <div class="text-[12px] text-muted-foreground">作用于新建账号与修改密码</div>
                    </div>
                    <Input aria-label="密码最小长度" v-model="form.auth.passwordPolicy.minLength" type="number" :class="cn(inputClass, 'w-[100px] tabular text-right')" min="4" max="128" />
                  </div>
                  <div class="flex flex-wrap gap-5">
                    <label class="flex cursor-pointer items-center gap-2 text-[13.5px]"><Checkbox v-model="form.auth.passwordPolicy.requireLetter" />必须包含字母</label>
                    <label class="flex cursor-pointer items-center gap-2 text-[13.5px]"><Checkbox v-model="form.auth.passwordPolicy.requireDigit" />必须包含数字</label>
                  </div>
                </div>
              </div>
            </section>
          </template>

          <!-- Behavior & Storage -->
          <template v-if="activeTab === 'behavior'">
            <section class="surface-card overflow-hidden">
              <div class="flex items-center gap-2.5 border-b border-border px-5 py-4"><Clock class="size-4 text-primary" /><h2 class="text-[15px] font-semibold">启动与窗口行为</h2></div>
              <div class="divide-y divide-border/70">
                <div class="flex items-center justify-between gap-4 px-5 py-4">
                  <div><div class="text-[14px] font-medium">打开程序后自动启动服务</div><div class="text-[12.5px] text-muted-foreground">无需每次手动点击启动按钮</div></div>
                  <Switch aria-label="启动时自动启动服务" v-model="form.autoStart" />
                </div>
                <div class="flex items-center justify-between gap-4 px-5 py-4">
                  <div><div class="text-[14px] font-medium">关闭主窗口时最小化到系统托盘</div><div class="text-[12.5px] text-muted-foreground">服务保持在后台静默运行</div></div>
                  <Switch aria-label="关闭窗口时最小化到托盘" v-model="form.closeToTray" />
                </div>
              </div>
            </section>

            <section class="surface-card overflow-hidden">
              <div class="flex items-center gap-2.5 border-b border-border px-5 py-4"><HardDrive class="size-4 text-primary" /><h2 class="text-[15px] font-semibold">传输与日志保留</h2></div>
              <div class="divide-y divide-border/70">
                <div class="flex items-center justify-between gap-4 px-5 py-4">
                  <div><div class="text-[14px] font-medium">自动隐藏以「.」开头的系统文件</div><div class="text-[12.5px] text-muted-foreground">屏蔽 .DS_Store、.git 等点文件并拒绝读写</div></div>
                  <Switch aria-label="隐藏以点开头的文件" v-model="form.hideDotFiles" />
                </div>
                <div class="flex items-center justify-between gap-4 px-5 py-4">
                  <div><div class="text-[14px] font-medium">单文件上传大小限制</div><div class="text-[12.5px] text-muted-foreground">设为 0 表示不限制</div></div>
                  <div class="flex items-center gap-2">
                    <Input aria-label="上传大小限制" v-model="form.maxUploadMb" type="number" :class="cn(inputClass, 'w-[110px] tabular text-right')" min="0" max="1048576" />
                    <span class="text-[13px] text-muted-foreground">MB</span>
                  </div>
                </div>
                <div class="flex items-center justify-between gap-4 px-5 py-4">
                  <div><div class="text-[14px] font-medium">日志文件保留天数</div><div class="text-[12.5px] text-muted-foreground">按天轮转，自动清理过期日志（1–365 天）</div></div>
                  <div class="flex items-center gap-2">
                    <Input aria-label="日志保留天数" v-model="form.logRetentionDays" type="number" :class="cn(inputClass, 'w-[90px] tabular text-right')" min="1" max="365" />
                    <span class="text-[13px] text-muted-foreground">天</span>
                  </div>
                </div>
              </div>
            </section>
          </template>

          <!-- Config Management -->
          <template v-if="activeTab === 'config'">
            <section class="surface-card overflow-hidden">
              <div class="flex items-center gap-2.5 border-b border-border px-5 py-4"><FileCog class="size-4 text-primary" /><h2 class="text-[15px] font-semibold">配置文件导入与导出</h2></div>
              <div class="space-y-4 p-5">
                <p class="text-[13.5px] leading-relaxed text-muted-foreground">
                  所有账号、共享目录、文件规则与服务设置均以原子写入方式保存于 <code class="mono rounded bg-secondary px-1.5 py-0.5 text-[12px] text-foreground">%APPDATA%\WebDAVServer\config.json</code>。
                </p>
                <div class="flex flex-wrap gap-2.5">
                  <Button variant="outline" @click="exportConfig"><Download class="size-3.5" />导出配置</Button>
                  <Button variant="outline" @click="confirmImport = true"><Upload class="size-3.5" />导入配置</Button>
                  <Button variant="outline" @click="openConfigDir"><FolderOpen class="size-3.5" />打开配置文件夹</Button>
                </div>
              </div>
            </section>
            <div class="flex items-start gap-2.5 rounded-2xl border border-border bg-secondary/30 px-4 py-3 text-[13px] text-muted-foreground">
              <Info class="mt-0.5 size-4 shrink-0 text-primary" />
              <span>导入配置会完整覆盖当前配置；若服务正在运行，系统会按新配置自动平滑重启。</span>
            </div>

            <section class="surface-card flex flex-wrap items-center justify-between gap-4 p-5">
              <div class="flex items-center gap-3.5">
                <BrandLogo :size="38" :active="isRunning" />
                <div>
                  <div class="flex items-center gap-2">
                    <span class="text-[14.5px] font-semibold text-foreground">WebDAV Server</span>
                    <span class="mono rounded-md border border-border bg-secondary/70 px-1.5 py-0.5 text-[11.5px] font-medium text-foreground">v{{ appVersion }}</span>
                  </div>
                  <div class="mt-0.5 text-[12.5px] text-muted-foreground">RFC 4918 WebDAV 服务工作台 · 支持 HTTP/HTTPS、多目录挂载与实时规则过滤</div>
                </div>
              </div>
              <Badge variant="neutral">Windows x64</Badge>
            </section>
          </template>
        </div>
      </div>
    </div>

    <!-- Restart Notice Bar -->
    <div
      v-if="isRunning && restartNeeded"
      class="flex shrink-0 items-center justify-between gap-3 border-t border-primary/25 bg-accent px-5 py-3 sm:px-8"
    >
      <div class="flex items-center gap-2 text-[13px] font-medium text-accent-foreground">
        <Info class="size-4" />设置已保存，重启服务后将立即生效。
      </div>
      <Button size="sm" :loading="restarting" @click="restartNow"><RefreshCw class="size-3.5" />立即重启服务</Button>
    </div>

    <ConfirmDialog
      :open="leaveDialog"
      title="离开前，要放弃未保存的更改吗？"
      description="当前设置修改尚未保存。你可以继续编辑，或放弃修改并离开此页面。"
      confirm-text="放弃并离开"
      cancel-text="继续编辑"
      @update:open="(v) => { if (!v) finishLeave(false) }"
      @confirm="finishLeave(true)"
    />

    <DialogRoot :open="certDialog" @update:open="(v) => { if (!v) certDialog = false }">
      <DialogOverlay />
      <DialogContent title="生成自签名 TLS 证书" description="自动生成本地 HTTPS 证书与私钥并保存至配置目录" width="480px">
        <div class="flex flex-col gap-3">
          <div class="flex flex-col gap-1.5">
            <Label>证书包含的主机名 / IP（SAN）</Label>
            <textarea aria-label="证书包含的主机名或 IP" v-model="certHosts" :class="cn(textareaClass, 'font-mono text-[13px]')" rows="3" placeholder="localhost, 127.0.0.1, 192.168.1.24"></textarea>
            <div class="text-[12px] text-muted-foreground">已自动预填本机检测到的局域网 IPv4 地址。其他设备连接时需信任该证书。</div>
          </div>
        </div>
        <template #footer>
          <Button variant="outline" @click="certDialog = false">取消</Button>
          <Button :loading="generating" @click="generateCert"><Sparkles class="size-3.5" />立即生成</Button>
        </template>
      </DialogContent>
    </DialogRoot>

    <ConfirmDialog
      :open="confirmImport"
      title="确认导入配置文件？"
      description="导入后当前所有账号、目录挂载、后缀规则与服务设置都将被替换。"
      confirm-text="选择文件并导入"
      :loading="importing"
      @update:open="(v) => { if (!v) confirmImport = false }"
      @confirm="doImport"
    />
  </div>
</template>
