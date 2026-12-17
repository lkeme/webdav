<script setup>
import { ref, computed, onMounted, onBeforeUnmount, watch, nextTick } from 'vue';
import { toast } from 'vue-sonner';
import { useRoute } from 'vue-router';
import {
  Search, X, Download, FileDown, FolderOpen, Trash2, RefreshCw,
  Filter, Activity as ActivityIcon, CircleX, ArrowDownToLine, Pause, Play, Copy,
} from '@lucide/vue';
import { api, listen } from '@/api';
import { cn } from '@/lib/utils';
import Button from '@/components/ui/Button.vue';
import EmptyState from '@/components/ui/EmptyState.vue';
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue';
import Select from '@/components/ui/Select.vue';
import { inputClass } from '@/lib/cn';

const route = useRoute();
let disposed = false;
let requestVersion = 0;

const logs = ref([]);
const loading = ref(true);
const loadError = ref('');
const live = ref(true);
const level = ref('ALL');
const keyword = ref(typeof route.query.q === 'string' ? route.query.q : '');
const kind = ref(['access', 'system'].includes(route.query.kind) ? route.query.kind : 'all');
const autoScroll = ref(true);
const expanded = ref(new Set());
const confirmClear = ref(false);
const clearing = ref(false);
const listRef = ref(null);

let timer = null;
let offLog = null;
let keywordTimer = null;

const levelOptions = [
  { value: 'ALL', label: '全部级别' },
  { value: 'INFO', label: 'INFO' },
  { value: 'WARN', label: 'WARN' },
  { value: 'ERROR', label: 'ERROR' },
];

const filtered = computed(() => {
  const q = keyword.value.trim().toLowerCase();
  return logs.value.filter((e) => {
    if (level.value !== 'ALL' && e.level !== level.value) return false;
    if (kind.value === 'errors') {
      if (e.level === 'INFO' && (!e.status || e.status < 400)) return false;
    } else if (kind.value !== 'all' && e.kind !== kind.value) {
      return false;
    }
    if (!q) return true;
    return `${e.clientIp} ${e.username} ${e.method} ${e.path} ${e.status} ${e.message}`.toLowerCase().includes(q);
  });
});

const summary = computed(() => {
  const total = logs.value.length;
  const err = logs.value.filter((e) => e.level === 'ERROR').length;
  const warn = logs.value.filter((e) => e.level === 'WARN').length;
  return { total, err, warn };
});

async function load(silent = false) {
  const version = ++requestVersion;
  if (!silent) loading.value = true;
  try {
    const result = await api.getLogs({
      level: level.value === 'ALL' ? null : level.value,
      keyword: keyword.value || null,
      limit: 1500,
    });
    if (disposed || version !== requestVersion) return;
    logs.value = result;
    loadError.value = '';
  } catch (e) {
    if (!disposed && version === requestVersion) loadError.value = String(e?.message || e).replace(/^Error:\s*/, '');
  } finally {
    if (!disposed && version === requestVersion) loading.value = false;
  }
}

async function clearAll() {
  clearing.value = true;
  try {
    await api.clearLogs();
    logs.value = [];
    toast.success('已清空内存中的日志', { description: '磁盘上的每日日志文件不受影响' });
    confirmClear.value = false;
  } catch (e) {
    toast.error('清空失败', { description: String(e?.message || e) });
  } finally { clearing.value = false; }
}

async function exportLogs() {
  try {
    const p = await api.exportLogs();
    if (p) toast.success('日志已导出', { description: p });
  } catch (e) { toast.error('导出失败', { description: String(e?.message || e) }); }
}

async function exportDiagnostics() {
  try {
    const p = await api.exportDiagnostics();
    if (p) toast.success('诊断包已导出', { description: p });
  } catch (e) { toast.error('导出失败', { description: String(e?.message || e) }); }
}

async function openLogDir() {
  try { await api.openLogDir(); }
  catch (e) { toast.error('打开目录失败', { description: String(e?.message || e) }); }
}

function toggleExpand(key) {
  const next = new Set(expanded.value);
  if (next.has(key)) next.delete(key); else next.add(key);
  expanded.value = next;
}

function rowKey(e, i) {
  return `${e.time}-${e.method}-${e.path}-${e.status}-${i}`;
}

function levelBadge(l) {
  if (l === 'ERROR') return 'text-destructive';
  if (l === 'WARN') return 'text-warning';
  return 'text-primary';
}

function methodPill(m) {
  if (['PUT', 'POST', 'MKCOL', 'DELETE', 'MOVE', 'COPY'].includes(m)) return 'border-warning/30 bg-warning/10 text-warning';
  if (['PROPFIND', 'OPTIONS', 'HEAD'].includes(m)) return 'border-primary/20 bg-accent text-primary';
  return 'border-border bg-secondary text-secondary-foreground';
}

function statusTone(s) {
  if (!s) return 'text-muted-foreground';
  if (s >= 500) return 'text-destructive';
  if (s >= 400) return 'text-warning';
  return 'text-success';
}

async function copyEntry(e) {
  const line = `${e.time} [${e.level}] ${e.kind === 'system' ? e.message : `${e.method} ${e.path} -> ${e.status} (${e.durationMs}ms)`}`;
  try { await navigator.clipboard.writeText(line); toast.success('日志条目已复制'); } catch (_) {}
}

function scrollToBottom() {
  nextTick(() => {
    if (listRef.value) listRef.value.scrollTop = listRef.value.scrollHeight;
  });
}

onMounted(async () => {
  await load();
  if (disposed) return;
  try {
    const unsub = await listen('log-entry', (ev) => {
      if (!live.value) return;
      logs.value = [...logs.value.slice(-1499), ev.payload];
      if (autoScroll.value) scrollToBottom();
    });
    if (disposed) unsub(); else offLog = unsub;
  } catch (_) {
    if (!disposed) timer = setInterval(() => { if (live.value) load(true); }, 4000);
  }
  if (autoScroll.value) scrollToBottom();
});

onBeforeUnmount(() => {
  disposed = true;
  clearInterval(timer);
  if (offLog) offLog();
  clearTimeout(keywordTimer);
});

watch([level, kind], () => load(true));
watch(live, (value) => { if (value) load(true); });
watch(() => route.query.q, (value) => { keyword.value = typeof value === 'string' ? value : ''; load(true); });

function onKeywordInput() {
  clearTimeout(keywordTimer);
  keywordTimer = setTimeout(() => load(true), 220);
}
function clearKeyword() {
  keyword.value = '';
  clearTimeout(keywordTimer);
  load(true);
}

const hasFilter = computed(() => level.value !== 'ALL' || !!keyword.value.trim() || kind.value !== 'all');
function clearFilters() {
  clearTimeout(keywordTimer);
  keyword.value = '';
  level.value = 'ALL';
  kind.value = 'all';
  load(true);
}
</script>

<template>
  <div class="flex h-full min-h-0 flex-col">
    <!-- Top Controls -->
    <div class="shrink-0 border-b border-border bg-card/65 px-5 py-5 backdrop-blur-md sm:px-8">
      <div class="mx-auto max-w-[1260px] space-y-4">
        <div class="flex flex-wrap items-end justify-between gap-3">
          <div>
            <span class="mono text-[11px] font-semibold tracking-[0.16em] text-primary uppercase">Observability</span>
            <h1 class="mt-0.5 text-[24px] font-semibold tracking-tight">活动日志</h1>
            <p class="mt-0.5 text-[13px] text-muted-foreground">实时追踪每次 WebDAV 请求耗时、来源 IP 与异常拦截状态。</p>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <Button variant="outline" size="sm" @click="load()"><RefreshCw :class="cn('size-3.5', loading && 'animate-spin')" />刷新</Button>
            <Button variant="outline" size="sm" @click="exportLogs"><Download class="size-3.5" />导出日志</Button>
            <Button variant="outline" size="sm" @click="exportDiagnostics"><FileDown class="size-3.5" />诊断包</Button>
            <Button variant="outline" size="sm" @click="openLogDir"><FolderOpen class="size-3.5" />日志目录</Button>
            <Button variant="ghost" size="sm" class="text-destructive hover:bg-destructive/10 hover:text-destructive" @click="confirmClear = true">
              <Trash2 class="size-3.5" />清空
            </Button>
          </div>
        </div>

        <!-- Filter & Stream Toolbar -->
        <div class="flex flex-wrap items-center gap-2.5">
          <Select aria-label="筛选日志级别" v-model="level" :options="levelOptions" size="sm" class="w-[120px]" />

          <div class="inline-flex rounded-xl bg-secondary/80 p-1 text-[12.5px]">
            <button
              v-for="opt in [{ k: 'all', l: '全部' }, { k: 'access', l: '访问' }, { k: 'system', l: '系统' }, { k: 'errors', l: '异常' }]"
              :key="opt.k"
              :class="cn('rounded-lg px-2.5 py-1 font-medium transition-all', kind === opt.k ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground')"
              @click="kind = opt.k"
            >{{ opt.l }}</button>
          </div>

          <div class="relative min-w-[200px] max-w-[340px] flex-1">
            <Search class="pointer-events-none absolute left-3 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground/70" />
            <input
              v-model="keyword"
              :class="cn(inputClass, 'h-8.5 pl-8 pr-8 text-[13px]')"
              aria-label="搜索日志"
              placeholder="搜索 IP、账号、路径或状态码…"
              @keydown.esc="clearKeyword"
              @keydown.enter="load()"
              @input="onKeywordInput"
            />
            <button v-if="keyword" class="absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground" aria-label="清除搜索" @click="clearKeyword">
              <X class="size-3.5" />
            </button>
          </div>

          <div class="ml-auto flex flex-wrap items-center gap-2.5 text-[12.5px]">
            <span class="tabular text-muted-foreground">共 {{ summary.total }} 条</span>
            <span v-if="summary.warn" class="rounded-md bg-warning/10 px-2 py-0.5 tabular font-medium text-warning">警告 {{ summary.warn }}</span>
            <span v-if="summary.err" class="rounded-md bg-destructive/10 px-2 py-0.5 tabular font-medium text-destructive">错误 {{ summary.err }}</span>

            <button
              :class="cn('inline-flex h-8 items-center gap-1.5 rounded-xl border px-3 font-medium transition-colors', live ? 'border-success/30 bg-success/10 text-success' : 'border-border bg-card text-muted-foreground')"
              @click="live = !live"
            >
              <span v-if="live" class="size-1.5 rounded-full bg-success animate-[pulse-soft_2s_ease-in-out_infinite]"></span>
              <component :is="live ? Pause : Play" class="size-3" />{{ live ? '实时监听' : '已暂停' }}
            </button>
            <button
              :class="cn('inline-flex h-8 items-center gap-1.5 rounded-xl border px-3 font-medium transition-colors', autoScroll ? 'border-primary/30 bg-accent text-accent-foreground' : 'border-border bg-card text-muted-foreground')"
              @click="autoScroll = !autoScroll"
            >
              <ArrowDownToLine class="size-3" />自动滚动
            </button>
          </div>
        </div>
      </div>
    </div>

    <!-- Stream Body -->
    <div class="min-h-0 flex-1 px-5 py-4 sm:px-8">
      <div class="mx-auto flex h-full max-w-[1260px] flex-col">
        <div v-if="loadError" class="flex flex-1 flex-col items-center justify-center gap-2 text-center">
          <CircleX class="size-6 text-destructive" />
          <div class="text-[15px] font-medium">读取日志失败</div>
          <div class="text-[13px] text-muted-foreground">{{ loadError }}</div>
          <Button variant="outline" size="sm" class="mt-2" @click="load()">重试</Button>
        </div>

        <div v-else-if="loading && !logs.length" class="space-y-2.5">
          <div v-for="i in 8" :key="i" class="shimmer h-10 rounded-xl"></div>
        </div>

        <div v-else-if="!filtered.length && hasFilter" class="flex flex-1 items-center justify-center">
          <EmptyState :icon="Filter" title="没有符合条件的日志" description="调整筛选条件或搜索关键词后重试。">
            <template #action><Button variant="outline" size="sm" @click="clearFilters">清除筛选</Button></template>
          </EmptyState>
        </div>

        <div v-else-if="!filtered.length" class="flex flex-1 items-center justify-center">
          <EmptyState
            :icon="ActivityIcon"
            title="暂无活动日志"
            description="服务启动并有客户端访问后，请求记录会按时间顺序实时呈现在这里。"
          />
        </div>

        <div v-else class="surface-card flex min-h-0 flex-1 flex-col overflow-hidden">
          <!-- Column Headers -->
          <div class="mono flex shrink-0 items-center gap-3 border-b border-border bg-secondary/35 px-4 py-2 text-[11.5px] font-semibold text-muted-foreground">
            <span class="w-[70px]">时间</span>
            <span class="w-[48px]">级别</span>
            <span class="hidden w-[118px] lg:block">客户端 IP</span>
            <span class="hidden w-[90px] md:block">账号</span>
            <span class="w-[76px]">方法</span>
            <span class="min-w-0 flex-1">路径 / 事件描述</span>
            <span class="w-[46px] text-right">状态</span>
            <span class="hidden w-[62px] text-right sm:block">耗时</span>
          </div>

          <div ref="listRef" class="scroll-area flex-1 divide-y divide-border/60">
            <div
              v-for="(e, i) in filtered"
              :key="rowKey(e, i)"
              :class="cn('transition-colors hover:bg-secondary/35', e.level === 'ERROR' && 'bg-destructive/[0.03]')"
            >
              <button
                class="flex w-full items-center gap-3 px-4 py-2.5 text-left text-[13px]"
                :aria-expanded="expanded.has(rowKey(e, i))"
                @click="toggleExpand(rowKey(e, i))"
              >
                <span class="mono w-[70px] shrink-0 text-[12px] tabular text-muted-foreground">{{ (e.time || '').slice(11, 19) }}</span>
                <span :class="cn('mono w-[48px] shrink-0 text-[11.5px] font-semibold', levelBadge(e.level))">{{ e.level }}</span>
                <span class="mono hidden w-[118px] shrink-0 truncate text-[12.5px] text-muted-foreground lg:block">{{ e.kind === 'system' ? 'localhost' : (e.clientIp || '-') }}</span>
                <span class="hidden w-[90px] shrink-0 truncate text-[12.5px] md:block">{{ e.kind === 'system' ? '系统' : (e.username || '匿名') }}</span>
                <span class="w-[76px] shrink-0">
                  <span
                    v-if="e.kind === 'access'"
                    class="mono inline-flex rounded-md border px-1.5 py-0.5 text-[10.5px] font-semibold"
                    :class="methodPill(e.method)"
                  >
                    {{ e.method }}
                  </span>
                  <span v-else class="mono inline-flex rounded-md border border-border bg-secondary px-1.5 py-0.5 text-[10.5px] text-muted-foreground">
                    SYS
                  </span>
                </span>
                <span class="min-w-0 flex-1 truncate">
                  <span v-if="e.kind === 'system'" class="text-foreground/85">{{ e.message }}</span>
                  <span v-else class="mono text-foreground">{{ e.path }}</span>
                </span>
                <span :class="cn('mono w-[46px] shrink-0 text-right text-[12.5px] font-semibold tabular', statusTone(e.status))">{{ e.status || '—' }}</span>
                <span class="mono hidden w-[62px] shrink-0 text-right text-[12px] tabular text-muted-foreground sm:block">{{ e.durationMs ? `${e.durationMs}ms` : '—' }}</span>
              </button>

              <!-- Expanded Inspector -->
              <div v-if="expanded.has(rowKey(e, i))" class="border-t border-border/60 bg-secondary/25 px-4 py-3 text-[12.5px]">
                <div class="flex flex-wrap items-center justify-between gap-2 pb-2">
                  <span class="font-semibold text-foreground">请求详情检查器</span>
                  <button class="inline-flex items-center gap-1 text-primary hover:underline" @click="copyEntry(e)">
                    <Copy class="size-3" />复制记录
                  </button>
                </div>
                <dl class="grid grid-cols-1 gap-x-6 gap-y-1.5 sm:grid-cols-3">
                  <div class="flex gap-2"><dt class="w-[62px] shrink-0 text-muted-foreground">完整时间</dt><dd class="mono selectable">{{ e.time }}</dd></div>
                  <div class="flex gap-2"><dt class="w-[62px] shrink-0 text-muted-foreground">客户端</dt><dd class="mono selectable">{{ e.clientIp || '-' }}</dd></div>
                  <div class="flex gap-2"><dt class="w-[62px] shrink-0 text-muted-foreground">账号</dt><dd>{{ e.username || (e.kind === 'access' ? '匿名访问' : '系统') }}</dd></div>
                  <div v-if="e.kind === 'access'" class="flex gap-2 sm:col-span-3"><dt class="w-[62px] shrink-0 text-muted-foreground">请求路径</dt><dd class="mono break-all selectable">{{ e.path }}</dd></div>
                  <div v-if="e.message" class="flex gap-2 sm:col-span-3"><dt class="w-[62px] shrink-0 text-muted-foreground">附加信息</dt><dd class="selectable text-foreground/90">{{ e.message }}</dd></div>
                </dl>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <ConfirmDialog
      :open="confirmClear"
      title="清空内存中的日志？"
      description="仅清空当前界面显示的内存缓冲，磁盘上按天轮转的日志文件不会被删除。"
      confirm-text="清空日志"
      destructive
      :loading="clearing"
      @update:open="(v) => { if (!v) confirmClear = false }"
      @confirm="clearAll"
    />
  </div>
</template>
