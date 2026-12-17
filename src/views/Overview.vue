<script setup>
import { computed, onMounted, onBeforeUnmount, ref } from 'vue';
import { useRouter } from 'vue-router';
import { toast } from 'vue-sonner';
import {
  Play, RotateCw, Copy, Check, ArrowUpRight, ArrowRight,
  Users, FolderOpen, ShieldCheck, Globe, Plus, RefreshCw,
  CircleAlert, Lock, Activity, Cable, Search, X, ChevronDown,
  QrCode as QrIcon, Clock, Sparkles, Shield, ArrowDownToLine, ArrowUpFromLine,
} from '@lucide/vue';
import { api } from '@/api';
import { appConfig, serverStatus, startupWarning, connectionError } from '@/store';
import { formatBytes, formatSpeed, formatUptime } from '@/lib/format';
import Button from '@/components/ui/Button.vue';
import Badge from '@/components/ui/Badge.vue';
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue';
import ShareIllustration from '@/components/ShareIllustration.vue';
import SparklineChart from '@/components/SparklineChart.vue';
import QrCode from '@/components/QrCode.vue';

const emit = defineEmits(['connect']);
const router = useRouter();

const stats = ref({
  totalRequests: 0,
  readRequests: 0,
  writeRequests: 0,
  errorRequests: 0,
  authFailures: 0,
  bytesRead: 0,
  bytesWritten: 0,
  readBps: 0,
  writeBps: 0,
  uptimeSeconds: 0,
  connections: 0,
  activeUsers: 0,
  activeMounts: 0,
  activeRules: 0,
  activityHistory: [],
  mountHits: {},
});
const mountHealthMap = ref({});
const recentLogs = ref([]);
const busy = ref('');
const copied = ref('');
const loaded = ref(false);
const loadError = ref('');
const query = ref('');
const filter = ref('all');
const allUrls = ref(false);
const showQr = ref(false);
const confirmAction = ref('');

let timer;
let copyTimer;
let fetching = false;
let disposed = false;

const cfg = computed(() => appConfig.value);
const isRunning = computed(() => serverStatus.value.status === 'running');
const isBusy = computed(() => ['starting', 'stopping'].includes(serverStatus.value.status) || !!busy.value);
const mounts = computed(() => cfg.value?.mounts || []);
const enabledMounts = computed(() => mounts.value.filter((m) => m.enabled));
const enabledUsers = computed(() => (cfg.value?.users || []).filter((u) => u.enabled));
const enabledRules = computed(() => (cfg.value?.extRules || []).filter((r) => r.enabled));

const filteredMounts = computed(() =>
  mounts.value.filter((m) => {
    const matchFilter =
      filter.value === 'all' || (filter.value === 'enabled' ? m.enabled : !m.enabled);
    const q = query.value.trim().toLowerCase();
    const matchQuery = !q || `${m.name} ${m.urlPath} ${m.localPath}`.toLowerCase().includes(q);
    return matchFilter && matchQuery;
  })
);

const urls = computed(() => (isRunning.value ? serverStatus.value.urls || [] : []));
const lanUrl = computed(() => {
  return urls.value.find((u) => {
    try {
      const h = new URL(u).hostname;
      return !['127.0.0.1', 'localhost', '[::1]'].includes(h);
    } catch (_) {
      return false;
    }
  }) || urls.value[0] || '';
});
const visibleUrls = computed(() => (allUrls.value ? urls.value : urls.value.slice(0, 2)));

const statusLabel = computed(() => ({
  running: '服务运行中',
  stopped: '服务未启动',
  starting: '正在启动…',
  stopping: '正在停止…',
  error: '服务异常',
}[serverStatus.value.status] || '等待服务'));

const needsAccount = computed(() => !enabledUsers.value.length && !cfg.value?.server.anonymous.enabled);
const setupNeeded = computed(() => !mounts.value.length || needsAccount.value);

const readPercent = computed(() => {
  const total = stats.value.readRequests + stats.value.writeRequests;
  if (!total) return 50;
  return Math.round((stats.value.readRequests / total) * 100);
});

function urlTag(url) {
  try {
    return ['127.0.0.1', 'localhost', '[::1]'].includes(new URL(url).hostname) ? '本机' : '局域网';
  } catch (_) {
    return '地址';
  }
}

function methodColor(m) {
  if (['PUT', 'POST', 'MKCOL', 'DELETE', 'MOVE', 'COPY'].includes(m)) {
    return 'bg-warning/12 text-warning border-warning/25';
  }
  if (['PROPFIND', 'OPTIONS', 'HEAD'].includes(m)) {
    return 'bg-accent text-accent-foreground border-primary/20';
  }
  return 'bg-secondary text-secondary-foreground border-border';
}

async function refresh() {
  if (fetching) return;
  fetching = true;
  try {
    const [nextStats, logs, healthList] = await Promise.all([
      api.getStats(),
      api.getLogs({ limit: 8 }),
      api.getMountsHealth().catch(() => []),
    ]);
    if (disposed) return;
    stats.value = nextStats;
    recentLogs.value = logs.slice(-7).reverse();
    const map = {};
    for (const h of healthList) map[h.id] = h;
    mountHealthMap.value = map;
    loadError.value = '';
  } catch (e) {
    if (!disposed) loadError.value = String(e?.message || e);
  } finally {
    fetching = false;
    if (!disposed) loaded.value = true;
  }
}

async function control(action) {
  if (isBusy.value) return;
  busy.value = action;
  try {
    serverStatus.value = await (
      action === 'start' ? api.startServer(null) : action === 'stop' ? api.stopServer() : api.restartServer()
    );
    confirmAction.value = '';
    toast.success({ start: '服务已启动', stop: '服务已停止', restart: '服务已重启' }[action]);
    refresh();
  } catch (e) {
    toast.error('操作未完成', { description: String(e?.message || e) });
  } finally {
    busy.value = '';
  }
}

function requestControl(action) {
  if (serverStatus.value.connections > 0 && action !== 'start') confirmAction.value = action;
  else control(action);
}

async function copyText(text, label = '已复制到剪贴板') {
  try {
    await navigator.clipboard.writeText(text);
    copied.value = text;
    toast.success(label);
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => { copied.value = ''; }, 1800);
  } catch (_) {
    toast.error('复制失败，请手动复制');
  }
}

async function copyMountUrl(m) {
  if (!isRunning.value || !urls.value.length) {
    toast.info('启动服务后即可复制共享目录地址');
    return;
  }
  const full = `${lanUrl.value.replace(/\/$/, '')}${m.urlPath}`;
  await copyText(full, `已复制 ${m.name || m.urlPath} 访问地址`);
}

async function dismissWarning() {
  startupWarning.value = null;
  try { await api.dismissStartupWarning(); } catch (_) {}
}

function openMount(m) {
  router.push({ path: '/mounts', query: { id: m.id } });
}

onMounted(() => {
  refresh();
  timer = setInterval(refresh, 3000);
});
onBeforeUnmount(() => {
  disposed = true;
  clearInterval(timer);
  clearTimeout(copyTimer);
});
</script>

<template>
  <div class="scroll-area h-full">
    <div class="mx-auto max-w-[1280px] space-y-6 px-5 py-6 sm:px-8 sm:py-7">
      <!-- Page Header -->
      <header class="flex flex-wrap items-end justify-between gap-4">
        <div>
          <span class="mono text-[11px] font-semibold tracking-[0.16em] text-primary uppercase">WebDAV Workspace</span>
          <h1 class="mt-1 text-[26px] font-semibold tracking-tight text-foreground sm:text-[28px]">共享工作台</h1>
          <p class="mt-1 text-[13.5px] text-muted-foreground">
            管理本地磁盘挂载、访问账号与实时传输状态，让文件在设备间自然流动。
          </p>
        </div>
        <div class="flex items-center gap-2">
          <Button variant="outline" size="sm" @click="emit('connect')">
            <Cable class="size-3.5" />连接设备
          </Button>
          <Button variant="outline" size="sm" @click="router.push('/mounts?create=1')">
            <Plus class="size-3.5" />添加目录
          </Button>
        </div>
      </header>

      <!-- First-run Startup Warning (e.g. Initial Admin Password) -->
      <section
        v-if="startupWarning"
        class="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-warning/35 bg-warning/10 px-5 py-4"
        role="status"
      >
        <div class="flex min-w-0 flex-1 items-start gap-3">
          <span class="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-xl bg-warning/15 text-warning">
            <Sparkles class="size-4" />
          </span>
          <div class="min-w-0">
            <div class="text-[13.5px] font-semibold text-foreground">首次启动安全提示</div>
            <p class="mt-0.5 text-[13px] leading-relaxed text-foreground/85 selectable">{{ startupWarning }}</p>
          </div>
        </div>
        <div class="flex items-center gap-2">
          <Button size="sm" variant="outline" @click="router.push('/users')">去修改密码</Button>
          <Button size="sm" variant="ghost" @click="dismissWarning">已知晓</Button>
        </div>
      </section>

      <!-- Setup Onboarding Strip -->
      <section
        v-if="setupNeeded"
        class="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-primary/25 bg-accent/60 px-5 py-4"
      >
        <div class="flex items-center gap-3">
          <span class="flex size-9 shrink-0 items-center justify-center rounded-xl bg-primary text-primary-foreground shadow-xs">
            <Plus class="size-4.5" />
          </span>
          <div>
            <div class="text-[14px] font-semibold text-foreground">
              {{ !mounts.length ? '从添加第一个共享目录开始' : '还差一步：配置访问账号' }}
            </div>
            <div class="mt-0.5 text-[13px] text-muted-foreground">
              {{ !mounts.length ? '选择一个本地文件夹，它会自动成为客户端可挂载的 WebDAV 目录。' : '创建一个账号，或在安全设置中按需开启匿名只读访问。' }}
            </div>
          </div>
        </div>
        <Button size="sm" @click="router.push(!mounts.length ? '/mounts?create=1' : '/users?create=1')">
          {{ !mounts.length ? '添加共享目录' : '新建账号' }}<ArrowRight class="size-3.5" />
        </Button>
      </section>

      <!-- Hero Service Stage -->
      <section class="surface-hero overflow-hidden" aria-label="服务控制与连接">
        <div class="flex flex-col justify-between gap-6 p-6 sm:p-7 lg:flex-row lg:items-center">
          <div class="min-w-0 flex-1">
            <!-- Status + Protocol + Uptime pills -->
            <div class="flex flex-wrap items-center gap-2">
              <span
                class="inline-flex items-center gap-2 rounded-full border px-2.5 py-1 text-[12px] font-medium"
                :class="
                  serverStatus.status === 'error'
                    ? 'border-destructive/30 bg-destructive/10 text-destructive'
                    : isRunning
                      ? 'border-success/30 bg-success/10 text-success'
                      : 'border-border bg-secondary/70 text-muted-foreground'
                "
              >
                <span
                  class="size-1.5 rounded-full"
                  :class="serverStatus.status === 'error' ? 'bg-destructive' : isRunning ? 'bg-success animate-[pulse-soft_2.4s_ease-in-out_infinite]' : 'bg-muted-foreground/50'"
                ></span>
                {{ statusLabel }}
              </span>

              <span class="mono rounded-full border border-border bg-secondary/50 px-2.5 py-1 text-[11.5px] font-medium text-muted-foreground">
                {{ isRunning ? (serverStatus.https ? 'HTTPS / TLS 1.3' : 'HTTP / RFC 4918') : `PORT :${cfg.server.port}` }}
              </span>

              <span
                v-if="isRunning"
                class="inline-flex items-center gap-1 rounded-full border border-border bg-card px-2.5 py-1 text-[12px] tabular text-muted-foreground"
              >
                <Clock class="size-3" />已运行 {{ formatUptime(stats.uptimeSeconds) }}
              </span>
            </div>

            <h2 class="mt-4 text-[22px] font-semibold tracking-tight text-foreground sm:text-[25px]">
              {{ isRunning ? '服务已就绪，随时连接。' : serverStatus.status === 'error' ? '服务运行遇到一点问题。' : '你的本地文件，准备好出发。' }}
            </h2>
            <p class="mt-1.5 max-w-[520px] text-[13.5px] leading-relaxed text-muted-foreground">
              {{
                isRunning
                  ? `当前正在共享 ${enabledMounts.length} 个目录，监听 ${serverStatus.host}:${serverStatus.port}，有 ${serverStatus.connections} 个活跃连接。`
                  : '启动本地 WebDAV 服务后，同一网络下的电脑、手机或 NAS 即可像本地磁盘一样访问你选择的目录。'
              }}
            </p>

            <!-- Hero Actions -->
            <div class="mt-5 flex flex-wrap items-center gap-2.5">
              <Button
                v-if="!isRunning"
                size="lg"
                :loading="!!busy"
                :disabled="isBusy || !!connectionError"
                @click="control('start')"
              >
                <Play class="size-4 fill-current" />启动服务
              </Button>
              <Button
                v-else
                size="lg"
                variant="outline"
                class="hover:border-destructive/35 hover:bg-destructive/8 hover:text-destructive"
                :loading="busy === 'stop'"
                :disabled="isBusy || !!connectionError"
                @click="requestControl('stop')"
              >
                <svg viewBox="0 0 16 16" class="size-3.5" fill="currentColor" aria-hidden="true">
                  <rect x="3" y="3" width="10" height="10" rx="2.5" />
                </svg>
                停止服务
              </Button>

              <Button
                v-if="isRunning"
                variant="ghost"
                :loading="busy === 'restart'"
                :disabled="isBusy || !!connectionError"
                @click="requestControl('restart')"
              >
                <RotateCw class="size-4" />重启服务
              </Button>

              <Button
                v-if="isRunning && lanUrl"
                variant="subtle"
                @click="showQr = !showQr"
              >
                <QrIcon class="size-4" />{{ showQr ? '收起二维码' : '手机扫码' }}
              </Button>

              <RouterLink
                v-if="!isRunning"
                to="/settings"
                class="inline-flex h-10 items-center gap-1.5 rounded-xl px-3 text-[13.5px] font-medium text-muted-foreground transition-colors hover:text-primary"
              >
                监听设置<ArrowRight class="size-3.5" />
              </RouterLink>
            </div>
          </div>

          <!-- Right Visual: Kinetic Bridge or QR Popover -->
          <div class="flex shrink-0 items-center justify-center">
            <div
              v-if="showQr && isRunning && lanUrl"
              class="flex items-center gap-4 rounded-2xl border border-border bg-secondary/35 p-4"
            >
              <QrCode :value="lanUrl" :size="120" />
              <div class="max-w-[160px] space-y-1.5 text-[12.5px]">
                <div class="font-semibold text-foreground">手机快速连接</div>
                <p class="text-muted-foreground leading-relaxed">使用支持 WebDAV 的 App 扫描左侧二维码。</p>
                <code class="mono block truncate text-[11.5px] text-primary">{{ lanUrl }}</code>
              </div>
            </div>
            <ShareIllustration
              v-else
              class="hidden sm:block"
              :running="isRunning"
              :connections="serverStatus.connections"
              :https="serverStatus.https"
            />
          </div>
        </div>

        <!-- Error Strip -->
        <div
          v-if="serverStatus.error"
          class="flex items-center gap-2.5 border-t border-destructive/20 bg-destructive/10 px-6 py-3 text-[13px] text-destructive"
          role="alert"
        >
          <CircleAlert class="size-4 shrink-0" />
          <span class="flex-1">{{ serverStatus.error }}</span>
          <RouterLink to="/activity" class="inline-flex items-center gap-1 font-medium underline-offset-4 hover:underline">
            查看日志<ArrowUpRight class="size-3.5" />
          </RouterLink>
        </div>

        <!-- Connection Addresses Strip -->
        <div class="flex flex-col gap-3 border-t border-border bg-secondary/25 px-6 py-3.5 sm:flex-row sm:items-center sm:justify-between">
          <div class="flex items-center gap-2 text-[13px] font-medium text-muted-foreground">
            <Globe class="size-4 text-primary" />
            <span>可用地址</span>
            <button class="text-[12px] text-primary hover:underline" @click="emit('connect')">连接教程</button>
          </div>

          <div v-if="!urls.length" class="flex items-center gap-2 text-[13px] text-muted-foreground">
            <span>启动服务后将在此显示局域网与本机连接地址</span>
            <code class="mono rounded-md border border-border bg-card px-2 py-0.5 text-[12px]">:{{ cfg.server.port }}</code>
          </div>

          <div v-else class="flex flex-1 flex-wrap items-center justify-end gap-2">
            <div
              v-for="url in visibleUrls"
              :key="url"
              class="inline-flex max-w-full items-center gap-2 rounded-xl border border-border bg-card px-3 py-1.5 shadow-2xs"
            >
              <Badge :variant="urlTag(url) === '局域网' ? 'primary' : 'neutral'">{{ urlTag(url) }}</Badge>
              <code class="mono truncate text-[12.5px] text-foreground selectable">{{ url }}</code>
              <button
                class="inline-flex size-6 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-secondary hover:text-primary"
                :aria-label="`复制 ${url}`"
                @click="copyText(url, '连接地址已复制')"
              >
                <Check v-if="copied === url" class="size-3.5 text-success" />
                <Copy v-else class="size-3.5" />
              </button>
            </div>
            <button
              v-if="urls.length > 2"
              class="inline-flex items-center gap-1 rounded-lg px-2 py-1 text-[12.5px] font-medium text-muted-foreground hover:bg-card hover:text-foreground"
              @click="allUrls = !allUrls"
            >
              {{ allUrls ? '收起' : `+${urls.length - 2} 个地址` }}
              <ChevronDown class="size-3.5 transition-transform" :class="allUrls && 'rotate-180'" />
            </button>
          </div>
        </div>
      </section>

      <!-- Bento Telemetry Strip -->
      <section class="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4" aria-label="运行指标">
        <!-- Total Requests + Live Sparkline -->
        <div class="surface-card flex flex-col justify-between p-4.5">
          <div class="flex items-center justify-between">
            <span class="text-[12.5px] font-medium text-muted-foreground">累计请求</span>
            <span class="rounded-md bg-accent px-1.5 py-0.5 text-[11px] font-medium text-primary">实时</span>
          </div>
          <div class="mt-2 flex items-end justify-between gap-3">
            <div class="text-[28px] font-semibold leading-none tracking-tight tabular text-foreground">
              {{ stats.totalRequests.toLocaleString() }}
            </div>
            <div class="w-[120px] shrink-0">
              <SparklineChart :points="stats.activityHistory" />
            </div>
          </div>
          <div class="mt-2.5 text-[12px] text-muted-foreground">最近 2 分钟请求脉冲</div>
        </div>

        <!-- Real-time Throughput & Read/Write Speed -->
        <div class="surface-card flex flex-col justify-between p-4.5">
          <div class="flex items-center justify-between">
            <span class="text-[12.5px] font-medium text-muted-foreground">实时传输速率</span>
            <span class="mono text-[11px] tabular text-muted-foreground">
              读 {{ readPercent }}%
            </span>
          </div>
          <div class="mt-2.5 grid grid-cols-2 gap-3">
            <div>
              <div class="flex items-center gap-1 text-[11.5px] text-muted-foreground">
                <ArrowDownToLine class="size-3 text-primary" />读取
              </div>
              <div class="mt-0.5 text-[16px] font-semibold tracking-tight tabular text-foreground">
                {{ formatSpeed(stats.readBps) }}
              </div>
              <div class="text-[11px] tabular text-muted-foreground">累计 {{ formatBytes(stats.bytesRead) }}</div>
            </div>
            <div>
              <div class="flex items-center gap-1 text-[11.5px] text-muted-foreground">
                <ArrowUpFromLine class="size-3 text-success" />写入
              </div>
              <div class="mt-0.5 text-[16px] font-semibold tracking-tight tabular text-foreground">
                {{ formatSpeed(stats.writeBps) }}
              </div>
              <div class="text-[11px] tabular text-muted-foreground">累计 {{ formatBytes(stats.bytesWritten) }}</div>
            </div>
          </div>
          <div class="mt-2.5 flex h-1.5 w-full overflow-hidden rounded-full bg-secondary">
            <div class="bg-primary transition-all duration-300" :style="{ width: `${readPercent}%` }"></div>
            <div class="bg-success transition-all duration-300" :style="{ width: `${100 - readPercent}%` }"></div>
          </div>
        </div>

        <!-- Resources Snapshot -->
        <div class="surface-card flex flex-col justify-between p-4.5">
          <div class="flex items-center justify-between">
            <span class="text-[12.5px] font-medium text-muted-foreground">资源配置</span>
            <RouterLink to="/mounts" class="text-[12px] text-primary hover:underline">管理</RouterLink>
          </div>
          <div class="mt-2.5 grid grid-cols-3 gap-2">
            <RouterLink to="/mounts" class="rounded-xl bg-secondary/45 px-2.5 py-2 transition-colors hover:bg-secondary">
              <div class="text-[18px] font-semibold tabular text-foreground">{{ enabledMounts.length }}</div>
              <div class="text-[11.5px] text-muted-foreground">目录</div>
            </RouterLink>
            <RouterLink to="/users" class="rounded-xl bg-secondary/45 px-2.5 py-2 transition-colors hover:bg-secondary">
              <div class="text-[18px] font-semibold tabular text-foreground">{{ enabledUsers.length }}</div>
              <div class="text-[11.5px] text-muted-foreground">账号</div>
            </RouterLink>
            <RouterLink to="/rules" class="rounded-xl bg-secondary/45 px-2.5 py-2 transition-colors hover:bg-secondary">
              <div class="text-[18px] font-semibold tabular text-foreground">{{ enabledRules.length }}</div>
              <div class="text-[11.5px] text-muted-foreground">规则</div>
            </RouterLink>
          </div>
        </div>

        <!-- Security & Errors -->
        <div class="surface-card flex flex-col justify-between p-4.5">
          <div class="flex items-center justify-between">
            <span class="text-[12.5px] font-medium text-muted-foreground">安全与健康</span>
            <RouterLink to="/settings?tab=security" class="text-[12px] text-primary hover:underline">策略</RouterLink>
          </div>
          <div class="mt-2 flex items-baseline justify-between">
            <div>
              <span class="text-[24px] font-semibold tabular" :class="stats.errorRequests > 0 ? 'text-warning' : 'text-foreground'">
                {{ stats.errorRequests }}
              </span>
              <span class="ml-1.5 text-[12px] text-muted-foreground">异常响应</span>
            </div>
            <span class="text-[12px] tabular text-muted-foreground">认证失败 {{ stats.authFailures }}</span>
          </div>
          <div class="mt-2.5 flex flex-wrap gap-1.5">
            <Badge :variant="cfg.server.https.enabled ? 'success' : 'neutral'">
              <Lock class="size-3" />{{ cfg.server.https.enabled ? 'HTTPS' : 'HTTP' }}
            </Badge>
            <Badge :variant="cfg.server.ipFilter.enabled ? 'primary' : 'neutral'">
              <Shield class="size-3" />{{ cfg.server.ipFilter.enabled ? (cfg.server.ipFilter.mode === 'whitelist' ? '白名单' : '黑名单') : 'IP 未限' }}
            </Badge>
          </div>
        </div>
      </section>

      <!-- Main Split Workspace: Mounts & Live Activity -->
      <div class="grid grid-cols-1 gap-6 lg:grid-cols-[minmax(0,1.45fr)_minmax(0,1fr)]">
        <!-- Mounts Overview -->
        <section class="surface-card flex flex-col overflow-hidden">
          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
            <div>
              <h2 class="text-[15.5px] font-semibold text-foreground">共享目录</h2>
              <p class="text-[12.5px] text-muted-foreground">点击任意目录可查看磁盘余量、文件预览与细粒度权限</p>
            </div>
            <div class="flex items-center gap-2">
              <div class="inline-flex rounded-lg bg-secondary/75 p-0.5 text-[12px]">
                <button
                  v-for="opt in [{ k: 'all', l: '全部' }, { k: 'enabled', l: '启用' }, { k: 'disabled', l: '停用' }]"
                  :key="opt.k"
                  class="rounded-md px-2.5 py-1 font-medium transition-all"
                  :class="filter === opt.k ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground'"
                  @click="filter = opt.k"
                >
                  {{ opt.l }}
                </button>
              </div>
              <div class="relative hidden w-[150px] sm:block">
                <Search class="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
                <input
                  v-model="query"
                  class="h-7.5 w-full rounded-lg border border-border bg-secondary/40 pl-8 pr-6 text-[12.5px] outline-none transition-colors focus:border-ring focus:bg-card"
                  placeholder="筛选目录…"
                />
                <button v-if="query" class="absolute right-2 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground" @click="query = ''">
                  <X class="size-3" />
                </button>
              </div>
            </div>
          </div>

          <div v-if="!mounts.length" class="flex flex-1 flex-col items-center justify-center px-6 py-12 text-center">
            <div class="mb-3 flex size-11 items-center justify-center rounded-xl border border-dashed border-border bg-secondary/50 text-primary">
              <FolderOpen class="size-5" />
            </div>
            <div class="text-[14.5px] font-medium">还没有共享目录</div>
            <p class="mt-1 max-w-[280px] text-[13px] text-muted-foreground">添加本地文件夹，它就会作为 WebDAV 挂载点暴露给客户端。</p>
            <Button size="sm" class="mt-4" @click="router.push('/mounts?create=1')"><Plus class="size-3.5" />添加第一个目录</Button>
          </div>

          <div v-else-if="!filteredMounts.length" class="flex flex-1 flex-col items-center justify-center px-6 py-12 text-center">
            <div class="text-[14px] font-medium">没有匹配的共享目录</div>
            <Button variant="outline" size="sm" class="mt-3" @click="query = ''; filter = 'all'">重置筛选</Button>
          </div>

          <div v-else class="divide-y divide-border/70">
            <div
              v-for="m in filteredMounts"
              :key="m.id"
              class="group flex items-center gap-3.5 px-5 py-3.5 transition-colors hover:bg-secondary/40"
            >
              <button class="flex min-w-0 flex-1 items-center gap-3.5 text-left" @click="openMount(m)">
                <span
                  class="flex size-10 shrink-0 items-center justify-center rounded-xl border"
                  :class="m.enabled ? 'border-primary/20 bg-accent text-primary' : 'border-border bg-secondary text-muted-foreground'"
                >
                  <FolderOpen class="size-4.5" />
                </span>
                <span class="min-w-0 flex-1">
                  <span class="flex items-center gap-2">
                    <strong class="truncate text-[14px] font-semibold text-foreground">{{ m.name || m.urlPath }}</strong>
                    <code class="mono shrink-0 rounded-md bg-secondary/80 px-1.5 py-0.5 text-[11.5px] text-primary">{{ m.urlPath }}</code>
                    <span
                      v-if="mountHealthMap[m.id] && !mountHealthMap[m.id].isDir"
                      class="rounded-md bg-destructive/10 px-1.5 py-0.5 text-[11px] font-medium text-destructive"
                    >
                      路径异常
                    </span>
                  </span>
                  <span class="mt-0.5 flex items-center gap-2 text-[12px] text-muted-foreground">
                    <span class="mono truncate">{{ m.localPath }}</span>
                    <template v-if="mountHealthMap[m.id]?.freeBytes != null">
                      <span class="opacity-40">·</span>
                      <span class="shrink-0 tabular">可用 {{ formatBytes(mountHealthMap[m.id].freeBytes) }}</span>
                    </template>
                    <template v-if="stats.mountHits?.[m.id]">
                      <span class="opacity-40">·</span>
                      <span class="shrink-0 tabular">{{ stats.mountHits[m.id] }} 次访问</span>
                    </template>
                  </span>
                </span>
              </button>

              <div class="flex shrink-0 items-center gap-2">
                <Badge :variant="!m.enabled ? 'neutral' : m.readOnly ? 'warning' : 'success'">
                  {{ !m.enabled ? '已停用' : m.readOnly ? '只读' : '读写' }}
                </Badge>
                <button
                  type="button"
                  class="inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground opacity-70 transition-all hover:bg-card hover:text-primary group-hover:opacity-100"
                  title="复制完整 WebDAV 地址"
                  aria-label="复制共享地址"
                  @click.stop="copyMountUrl(m)"
                >
                  <Check v-if="copied && copied === `${lanUrl.replace(/\/$/, '')}${m.urlPath}`" class="size-3.5 text-success" />
                  <Copy v-else class="size-3.5" />
                </button>
              </div>
            </div>
          </div>

          <div class="mt-auto flex items-center justify-between border-t border-border bg-secondary/20 px-5 py-3 text-[12.5px] text-muted-foreground">
            <span>共 {{ mounts.length }} 个配置 · {{ enabledMounts.length }} 个启用中</span>
            <RouterLink to="/mounts" class="inline-flex items-center gap-1 font-medium text-primary hover:underline">
              全部目录<ArrowRight class="size-3.5" />
            </RouterLink>
          </div>
        </section>

        <!-- Recent Activity Feed -->
        <section class="surface-card flex flex-col overflow-hidden">
          <div class="flex items-center justify-between border-b border-border px-5 py-4">
            <div>
              <h2 class="text-[15.5px] font-semibold text-foreground">最近动态</h2>
              <p class="text-[12.5px] text-muted-foreground">客户端请求与系统状态记录</p>
            </div>
            <RouterLink to="/activity" class="inline-flex items-center gap-1 text-[12.5px] font-medium text-primary hover:underline">
              完整日志<ArrowUpRight class="size-3.5" />
            </RouterLink>
          </div>

          <div v-if="loadError" class="flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center">
            <CircleAlert class="size-5 text-destructive" />
            <div class="text-[13.5px] text-muted-foreground">读取日志失败</div>
            <Button variant="outline" size="sm" @click="refresh"><RefreshCw class="size-3.5" />重试</Button>
          </div>

          <div v-else-if="!loaded" class="space-y-3 p-5">
            <div v-for="n in 4" :key="n" class="shimmer h-10 rounded-xl"></div>
          </div>

          <div v-else-if="!recentLogs.length" class="flex flex-1 flex-col items-center justify-center px-6 py-12 text-center">
            <div class="mb-3 flex size-10 items-center justify-center rounded-full bg-secondary text-muted-foreground">
              <Activity class="size-4.5" />
            </div>
            <div class="text-[14px] font-medium text-foreground">暂无活动记录</div>
            <p class="mt-1 max-w-[240px] text-[12.5px] text-muted-foreground">
              {{ isRunning ? '客户端发起连接后，每次请求都会实时出现在这里。' : '启动服务后即可开始记录访问。' }}
            </p>
          </div>

          <div v-else class="divide-y divide-border/70">
            <button
              v-for="(log, i) in recentLogs"
              :key="i"
              class="flex w-full items-center gap-3 px-5 py-3 text-left transition-colors hover:bg-secondary/40"
              @click="router.push({ path: '/activity', query: log.path ? { q: log.path } : { kind: 'system' } })"
            >
              <span
                v-if="log.kind === 'access'"
                class="mono inline-flex h-5.5 min-w-[54px] shrink-0 items-center justify-center rounded-md border px-1.5 text-[10.5px] font-semibold"
                :class="methodColor(log.method)"
              >
                {{ log.method }}
              </span>
              <span
                v-else
                class="inline-flex h-5.5 min-w-[54px] shrink-0 items-center justify-center rounded-md border border-border bg-secondary px-1.5 text-[10.5px] font-medium text-muted-foreground"
              >
                SYSTEM
              </span>

              <span class="min-w-0 flex-1">
                <strong class="block truncate text-[13px] font-medium text-foreground" :class="log.kind === 'access' && 'mono'">
                  {{ log.kind === 'system' ? log.message : log.path }}
                </strong>
                <small class="mt-0.5 block truncate text-[11.5px] text-muted-foreground">
                  {{ log.kind === 'system' ? '系统事件' : `${log.username || '匿名'} · ${log.clientIp || '本机'}` }}
                </small>
              </span>

              <span
                v-if="log.status"
                class="mono shrink-0 text-[12px] font-semibold tabular"
                :class="log.status >= 500 ? 'text-destructive' : log.status >= 400 ? 'text-warning' : 'text-success'"
              >
                {{ log.status }}
              </span>
              <time class="mono shrink-0 text-[11.5px] tabular text-muted-foreground">
                {{ (log.time || '').slice(11, 19) }}
              </time>
            </button>
          </div>

          <div class="mt-auto flex items-center justify-between border-t border-border bg-secondary/20 px-5 py-3 text-[12.5px] text-muted-foreground">
            <span class="flex items-center gap-1.5">
              <Users class="size-3.5" />{{ enabledUsers.length }} 账号 ·
              <ShieldCheck class="size-3.5" />{{ enabledRules.length }} 规则
            </span>
            <RouterLink to="/settings?tab=security" class="inline-flex items-center gap-1 font-medium text-primary hover:underline">
              安全配置<ArrowRight class="size-3.5" />
            </RouterLink>
          </div>
        </section>
      </div>
    </div>

    <ConfirmDialog
      :open="!!confirmAction"
      :title="confirmAction === 'restart' ? '重启服务？' : '停止服务？'"
      :description="`当前有 ${serverStatus.connections} 个活跃连接，此操作会中断正在进行的传输。`"
      :confirm-text="confirmAction === 'restart' ? '重启服务' : '停止服务'"
      :loading="!!busy"
      @update:open="(v) => { if (!v) confirmAction = '' }"
      @confirm="control(confirmAction)"
    />
  </div>
</template>
