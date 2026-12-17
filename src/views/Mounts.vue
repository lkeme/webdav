<script setup>
import { ref, computed, watch, onMounted } from 'vue';
import { toast } from 'vue-sonner';
import {
  ArrowLeft, Plus, Search, X, FolderTree, FolderOpen, Pencil, Trash2, Save,
  HardDrive, Upload, FolderPlus, Trash, Move, Copy, Eye, CircleCheck, CircleX,
  Loader2, Link2, RefreshCw, AlertTriangle, ExternalLink, FileText, Folder,
  ChevronRight, EyeOff, ShieldAlert, Ban,
} from '@lucide/vue';
import { api } from '@/api';
import { appConfig, serverStatus, setConfig } from '@/store';
import { cn } from '@/lib/utils';
import { formatBytes } from '@/lib/format';
import { useObjectNavigation } from '@/lib/objectNavigation';
import Button from '@/components/ui/Button.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import Checkbox from '@/components/ui/Checkbox.vue';
import Badge from '@/components/ui/Badge.vue';
import Select from '@/components/ui/Select.vue';
import EmptyState from '@/components/ui/EmptyState.vue';
import DialogRoot from '@/components/ui/DialogRoot.vue';
import DialogOverlay from '@/components/ui/DialogOverlay.vue';
import DialogContent from '@/components/ui/DialogContent.vue';
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue';
import { inputClass } from '@/lib/cn';

const emit = defineEmits(['config-changed']);

const query = ref('');
const healthMap = ref({}); // mount.id -> MountHealthInfo
const healthLoading = ref({});

// Directory preview state
const previewLoading = ref(false);
const previewError = ref('');
const previewData = ref(null);
const previewSubpath = ref('');
const previewUserId = ref('');

const dialogOpen = ref(false);
const editing = ref(null);
const form = ref({
  name: '', urlPath: '', localPath: '', readOnly: false, enabled: true,
  permissions: { upload: true, mkcol: true, delete: true, move: true, copy: true },
});
const formError = ref('');
const saving = ref(false);
const toggling = ref(false);
const pathCheck = ref(null);
const pathChecking = ref(false);
const confirmDelete = ref(null);
const deleting = ref(false);

const mounts = computed(() => appConfig.value?.mounts || []);
const users = computed(() => appConfig.value?.users || []);
const { selectedId, backToList } = useObjectNavigation(mounts, openCreate);

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return mounts.value;
  return mounts.value.filter((m) =>
    (m.name || '').toLowerCase().includes(q) ||
    m.urlPath.toLowerCase().includes(q) ||
    m.localPath.toLowerCase().includes(q)
  );
});
const selected = computed(() => mounts.value.find((m) => m.id === selectedId.value) || null);
const selectedHealth = computed(() => (selected.value ? healthMap.value[selected.value.id] : null));

const diskUsagePercent = computed(() => {
  const h = selectedHealth.value;
  if (!h || !h.totalBytes || h.freeBytes == null) return null;
  const used = Math.max(0, h.totalBytes - h.freeBytes);
  return Math.min(100, Math.round((used / h.totalBytes) * 100));
});

const subpathSegments = computed(() =>
  previewSubpath.value ? previewSubpath.value.split('/').filter(Boolean) : []
);

const userFilterOptions = computed(() => [
  { value: '', label: '全部视角（仅全局与目录规则）' },
  ...users.value.map((u) => ({ value: u.id, label: `账号：${u.username}`, hint: u.readOnly ? '只读' : '读写' })),
]);

async function refreshAllHealth() {
  try {
    const list = await api.getMountsHealth();
    const map = {};
    for (const h of list) map[h.id] = h;
    healthMap.value = map;
  } catch (_) {}
}

async function checkSingleHealth(m) {
  if (!m) return;
  healthLoading.value = { ...healthLoading.value, [m.id]: true };
  try {
    await refreshAllHealth();
  } finally {
    healthLoading.value = { ...healthLoading.value, [m.id]: false };
  }
}

async function loadPreview(mountId, subpath = '') {
  if (!mountId) return;
  previewLoading.value = true;
  previewError.value = '';
  previewSubpath.value = subpath;
  try {
    previewData.value = await api.previewMountDir(mountId, subpath || null, previewUserId.value || null);
  } catch (e) {
    previewError.value = String(e?.message || e).replace(/^Error:\s*/, '');
    previewData.value = null;
  } finally {
    previewLoading.value = false;
  }
}

watch(() => selected.value?.id, (id) => {
  if (id) {
    previewSubpath.value = '';
    loadPreview(id, '');
  } else {
    previewData.value = null;
  }
}, { immediate: true });

watch(previewUserId, () => {
  if (selected.value) loadPreview(selected.value.id, previewSubpath.value);
});

onMounted(() => { refreshAllHealth(); });

function enterFolder(name) {
  if (!selected.value) return;
  const next = previewSubpath.value ? `${previewSubpath.value}/${name}` : name;
  loadPreview(selected.value.id, next);
}

function jumpBreadcrumb(idx) {
  if (!selected.value) return;
  if (idx < 0) {
    loadPreview(selected.value.id, '');
    return;
  }
  const next = subpathSegments.value.slice(0, idx + 1).join('/');
  loadPreview(selected.value.id, next);
}

function permList(m) {
  if (m.readOnly) return [{ key: 'ro', label: '只读模式', icon: Eye, on: true }];
  const p = m.permissions || {};
  return [
    { key: 'upload', label: '上传', icon: Upload, on: p.upload },
    { key: 'mkcol', label: '新建目录', icon: FolderPlus, on: p.mkcol },
    { key: 'delete', label: '删除', icon: Trash, on: p.delete },
    { key: 'move', label: '移动', icon: Move, on: p.move },
    { key: 'copy', label: '复制', icon: Copy, on: p.copy },
  ];
}

function openCreate() {
  editing.value = null;
  form.value = {
    name: '', urlPath: '', localPath: '', readOnly: false, enabled: true,
    permissions: { upload: true, mkcol: true, delete: true, move: true, copy: true },
  };
  formError.value = '';
  pathCheck.value = null;
  dialogOpen.value = true;
}

function openEdit(m) {
  editing.value = m;
  form.value = {
    name: m.name || '',
    urlPath: m.urlPath,
    localPath: m.localPath,
    readOnly: m.readOnly,
    enabled: m.enabled,
    permissions: m.permissions ? { ...m.permissions } : { upload: true, mkcol: true, delete: true, move: true, copy: true },
  };
  formError.value = '';
  pathCheck.value = null;
  dialogOpen.value = true;
}

async function browse() {
  try {
    const p = await api.pickFolder();
    if (p) {
      form.value.localPath = p;
      if (!form.value.urlPath) {
        const seg = p.replace(/[\\/:*?"<>|]/g, '').trim().replace(/\s+/g, '_').replace(/[^A-Za-z0-9_\-]/g, '_').replace(/_+/g, '_').replace(/^_+|_+$/g, '').toLowerCase();
        if (seg) form.value.urlPath = '/' + seg;
      }
      await verifyPath();
    }
  } catch (e) {
    toast.error('选择目录失败', { description: String(e?.message || e) });
  }
}

async function verifyPath() {
  if (!form.value.localPath.trim()) { pathCheck.value = null; return; }
  pathChecking.value = true;
  try {
    pathCheck.value = await api.testMountPath(form.value.localPath);
  } catch (e) {
    pathCheck.value = { exists: false, isDir: false, writable: false, message: String(e?.message || e) };
  } finally {
    pathChecking.value = false;
  }
}

async function saveMount() {
  if (saving.value) return;
  formError.value = '';
  if (!form.value.localPath.trim()) { formError.value = '请选择本地文件夹'; return; }
  if (!form.value.urlPath.trim()) { formError.value = '请输入 URL 路径'; return; }
  saving.value = true;
  try {
    const args = {
      id: editing.value ? editing.value.id : null,
      name: form.value.name.trim(),
      urlPath: form.value.urlPath.trim(),
      localPath: form.value.localPath.trim(),
      readOnly: form.value.readOnly,
      enabled: form.value.enabled,
      permissions: form.value.readOnly
        ? { upload: false, mkcol: false, delete: false, move: false, copy: false }
        : form.value.permissions,
    };
    const cfg = editing.value ? await api.updateMount(args) : await api.addMount(args);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success(editing.value ? '共享目录已更新' : '共享目录已添加');
    dialogOpen.value = false;
    await refreshAllHealth();
    const m = (cfg.mounts || []).find((x) => x.urlPath === args.urlPath);
    if (m) {
      selectedId.value = m.id;
      loadPreview(m.id, '');
    }
  } catch (e) {
    formError.value = String(e?.message || e).replace(/^Error:\s*/, '');
  } finally {
    saving.value = false;
  }
}

async function toggleEnabled(m, val) {
  if (toggling.value) return;
  toggling.value = true;
  try {
    const cfg = await api.toggleMount(m.id, val);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success(val ? '目录已启用' : '目录已停用', { description: m.name || m.urlPath });
    if (val) refreshAllHealth();
  } catch (e) {
    toast.error('操作失败', { description: String(e?.message || e) });
  } finally { toggling.value = false; }
}

async function doDelete() {
  if (!confirmDelete.value) return;
  deleting.value = true;
  try {
    const label = confirmDelete.value.name || confirmDelete.value.urlPath;
    const cfg = await api.deleteMount(confirmDelete.value.id);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success('共享目录已删除', { description: label });
    confirmDelete.value = null;
  } catch (e) {
    toast.error('删除失败', { description: String(e?.message || e) });
  } finally {
    deleting.value = false;
  }
}

async function copyUrl(m) {
  if (serverStatus.value.status !== 'running') { toast.info('启动服务后即可复制可用地址'); return; }
  const lan = serverStatus.value.urls?.find((u) => !u.includes('127.0.0.1')) || serverStatus.value.urls?.[0];
  if (!lan) { toast.error('当前没有可用连接地址'); return; }
  const url = `${lan.replace(/\/$/, '')}${m.urlPath}`;
  try { await navigator.clipboard.writeText(url); toast.success('已复制访问地址', { description: url }); }
  catch (_) { toast.error('复制失败'); }
}

async function openFolder(path) {
  try { await api.openLocalFolder(path); }
  catch (e) { toast.error('打开本地目录失败', { description: String(e?.message || e) }); }
}
</script>

<template>
  <div class="flex h-full min-h-0">
    <!-- Left List Rail -->
    <aside
      class="flex w-full shrink-0 flex-col border-r border-border bg-sidebar/55 md:w-[304px]"
      :class="selected ? 'hidden md:flex' : 'flex'"
    >
      <div class="flex items-center justify-between border-b border-border px-4 py-4">
        <div class="flex items-center gap-2">
          <h1 class="text-[16px] font-semibold tracking-tight">共享目录</h1>
          <span class="rounded-md bg-secondary px-1.5 py-0.5 text-[11.5px] font-medium tabular text-muted-foreground">
            {{ mounts.length }}
          </span>
        </div>
        <Button size="sm" @click="openCreate"><Plus class="size-3.5" />添加</Button>
      </div>

      <div class="p-3">
        <div class="relative">
          <Search class="pointer-events-none absolute left-3 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground/70" />
          <input
            v-model="query"
            :class="cn(inputClass, 'h-8.5 pl-8 pr-8 text-[13px]')"
            aria-label="搜索共享目录"
            placeholder="搜索名称、路径或本地目录…"
            @keydown.enter="filtered.length && (selectedId = filtered[0].id)"
            @keydown.esc="query = ''"
          />
          <button
            v-if="query"
            class="absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground"
            aria-label="清除搜索"
            @click="query = ''"
          >
            <X class="size-3.5" />
          </button>
        </div>
      </div>

      <div class="scroll-area flex-1 space-y-1 px-2.5 pb-4">
        <button
          v-for="m in filtered"
          :key="m.id"
          :aria-pressed="selectedId === m.id"
          :class="cn(
            'group flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-all duration-150',
            selectedId === m.id ? 'bg-accent text-accent-foreground shadow-2xs' : 'hover:bg-secondary/65'
          )"
          @click="selectedId = m.id"
        >
          <span
            :class="cn(
              'flex size-9 shrink-0 items-center justify-center rounded-xl border',
              m.enabled ? 'border-primary/20 bg-card text-primary' : 'border-border bg-secondary text-muted-foreground'
            )"
          >
            <FolderTree class="size-4" />
          </span>
          <span class="min-w-0 flex-1">
            <span class="flex items-center gap-1.5">
              <span :class="cn('truncate text-[13.5px] font-semibold', !m.enabled && 'text-muted-foreground')">
                {{ m.name || m.urlPath }}
              </span>
              <span class="mono shrink-0 text-[11.5px] text-primary">{{ m.urlPath }}</span>
            </span>
            <span class="mt-0.5 flex items-center gap-1.5 text-[11.5px] text-muted-foreground">
              <span class="mono truncate">{{ m.localPath }}</span>
            </span>
          </span>
          <span
            class="size-2 shrink-0 rounded-full"
            :class="
              healthMap[m.id] && !healthMap[m.id].isDir
                ? 'bg-destructive'
                : m.enabled
                  ? 'bg-success'
                  : 'bg-muted-foreground/35'
            "
          ></span>
        </button>

        <EmptyState
          v-if="mounts.length && !filtered.length"
          :icon="Search"
          title="没有匹配的目录"
          :description="`未找到与「${query}」相关的共享目录`"
        >
          <template #action><Button variant="outline" size="sm" @click="query = ''">清除筛选</Button></template>
        </EmptyState>
        <EmptyState
          v-else-if="!mounts.length"
          :icon="FolderTree"
          title="还没有共享目录"
          description="添加一个本地文件夹，即可映射为独立的 WebDAV 目录。"
        >
          <template #action><Button size="sm" @click="openCreate"><Plus class="size-3.5" />添加目录</Button></template>
        </EmptyState>
      </div>
    </aside>

    <!-- Right Detail Canvas -->
    <div
      class="scroll-area min-w-0 flex-1"
      :class="selected ? 'block' : 'hidden md:block'"
    >
      <div v-if="!selected" class="flex h-full items-center justify-center">
        <EmptyState
          :icon="FolderTree"
          title="选择一个共享目录"
          description="在左侧选择任意目录查看磁盘余量、实时文件可见性与访问权限。"
        >
          <template #action><Button size="sm" @click="openCreate"><Plus class="size-3.5" />添加共享目录</Button></template>
        </EmptyState>
      </div>

      <div v-else class="mx-auto max-w-[920px] space-y-5 px-5 py-6 sm:px-8">
        <button
          class="inline-flex items-center gap-1.5 text-[13px] font-medium text-muted-foreground hover:text-foreground md:hidden"
          @click="backToList"
        >
          <ArrowLeft class="size-3.5" />返回目录列表
        </button>

        <!-- Detail Hero Header -->
        <section class="surface-card p-6">
          <div class="flex flex-wrap items-start justify-between gap-4">
            <div class="flex min-w-0 items-start gap-4">
              <span
                :class="cn(
                  'flex size-12 shrink-0 items-center justify-center rounded-2xl border',
                  selected.enabled ? 'border-primary/20 bg-accent text-primary' : 'border-border bg-secondary text-muted-foreground'
                )"
              >
                <FolderOpen class="size-5.5" />
              </span>
              <div class="min-w-0">
                <div class="flex flex-wrap items-center gap-2">
                  <h2 class="text-[21px] font-semibold tracking-tight">{{ selected.name || selected.urlPath }}</h2>
                  <Badge :variant="selected.enabled ? 'success' : 'neutral'">{{ selected.enabled ? '已启用' : '已停用' }}</Badge>
                  <Badge :variant="selected.readOnly ? 'warning' : 'primary'">{{ selected.readOnly ? '只读' : '可读写' }}</Badge>
                </div>
                <div class="mt-1.5 flex flex-wrap items-center gap-2 text-[13px] text-muted-foreground">
                  <code class="mono rounded-md bg-accent px-2 py-0.5 font-medium text-primary">{{ selected.urlPath }}</code>
                  <span>→</span>
                  <code class="mono break-all selectable">{{ selected.localPath }}</code>
                </div>
              </div>
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button variant="outline" size="sm" @click="copyUrl(selected)"><Link2 class="size-3.5" />复制地址</Button>
              <Button variant="outline" size="sm" @click="openFolder(selected.localPath)"><ExternalLink class="size-3.5" />打开文件夹</Button>
              <Button variant="outline" size="sm" @click="openEdit(selected)"><Pencil class="size-3.5" />编辑</Button>
              <Button variant="ghost" size="sm" class="text-destructive hover:bg-destructive/10 hover:text-destructive" @click="confirmDelete = selected">
                <Trash2 class="size-3.5" />删除
              </Button>
            </div>
          </div>

          <!-- Status Bento Row -->
          <div class="mt-5 grid grid-cols-1 gap-3 border-t border-border pt-5 sm:grid-cols-3">
            <!-- Disk & Health -->
            <div class="rounded-xl border border-border bg-secondary/25 p-3.5">
              <div class="flex items-center justify-between text-[12px] font-medium text-muted-foreground">
                <span>磁盘与路径状态</span>
                <button class="rounded p-0.5 hover:text-foreground" title="刷新健康检查" @click="checkSingleHealth(selected)">
                  <RefreshCw :class="cn('size-3.5', healthLoading[selected.id] && 'animate-spin')" />
                </button>
              </div>
              <div class="mt-2 flex items-center gap-1.5 text-[13.5px] font-semibold">
                <Loader2 v-if="healthLoading[selected.id]" class="size-4 animate-spin text-muted-foreground" />
                <template v-else-if="selectedHealth">
                  <CircleCheck v-if="selectedHealth.exists && selectedHealth.isDir" class="size-4" :class="selectedHealth.writable ? 'text-success' : 'text-warning'" />
                  <CircleX v-else class="size-4 text-destructive" />
                  <span :class="selectedHealth.exists && selectedHealth.isDir ? '' : 'text-destructive'">
                    {{ selectedHealth.message }}
                  </span>
                </template>
                <span v-else class="text-muted-foreground">检测中…</span>
              </div>
              <div v-if="selectedHealth?.freeBytes != null && selectedHealth?.totalBytes" class="mt-2.5 space-y-1">
                <div class="h-1.5 w-full overflow-hidden rounded-full bg-secondary">
                  <div
                    class="h-full rounded-full transition-all"
                    :class="diskUsagePercent > 90 ? 'bg-destructive' : 'bg-primary'"
                    :style="{ width: `${diskUsagePercent}%` }"
                  ></div>
                </div>
                <div class="flex justify-between text-[11.5px] tabular text-muted-foreground">
                  <span>可用 {{ formatBytes(selectedHealth.freeBytes) }}</span>
                  <span>共 {{ formatBytes(selectedHealth.totalBytes) }}</span>
                </div>
              </div>
            </div>

            <!-- Enable Switch -->
            <div class="rounded-xl border border-border bg-secondary/25 p-3.5">
              <div class="text-[12px] font-medium text-muted-foreground">服务可见性</div>
              <div class="mt-2.5 flex items-center gap-2.5">
                <Switch aria-label="启用共享目录" :disabled="toggling" :model-value="selected.enabled" @change="(v) => toggleEnabled(selected, v)" />
                <span class="text-[13.5px] font-medium">{{ selected.enabled ? '对外开放访问' : '已停用 (404)' }}</span>
              </div>
              <div class="mt-2 text-[11.5px] text-muted-foreground">创建于 {{ selected.createdAt || '未知' }}</div>
            </div>

            <!-- Permissions -->
            <div class="rounded-xl border border-border bg-secondary/25 p-3.5">
              <div class="text-[12px] font-medium text-muted-foreground">细粒度操作权限</div>
              <div class="mt-2 flex flex-wrap gap-1.5">
                <template v-if="selected.readOnly">
                  <Badge variant="warning"><Eye class="size-3" />仅浏览与下载</Badge>
                </template>
                <template v-else>
                  <Badge
                    v-for="p in permList(selected)"
                    :key="p.key"
                    :variant="p.on ? 'primary' : 'neutral'"
                    :class="!p.on && 'opacity-50 line-through'"
                  >
                    <component :is="p.icon" class="size-3" />{{ p.label }}
                  </Badge>
                </template>
              </div>
            </div>
          </div>
        </section>

        <!-- Live Directory & Rule Preview -->
        <section class="surface-card overflow-hidden">
          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
            <div>
              <h3 class="text-[15px] font-semibold">目录内容与规则生效预览</h3>
              <p class="text-[12.5px] text-muted-foreground">实时查看该目录在当前后缀规则下的客户端可见性与读写状态</p>
            </div>
            <div class="flex items-center gap-2">
              <Select
                v-model="previewUserId"
                :options="userFilterOptions"
                size="sm"
                class="w-[220px]"
                aria-label="模拟账号视角"
              />
              <Button variant="outline" size="sm" @click="loadPreview(selected.id, previewSubpath)">
                <RefreshCw :class="cn('size-3.5', previewLoading && 'animate-spin')" />
              </Button>
            </div>
          </div>

          <!-- Breadcrumb -->
          <div class="flex flex-wrap items-center gap-1.5 border-b border-border bg-secondary/25 px-5 py-2 text-[12.5px]">
            <button
              v-if="subpathSegments.length"
              class="mr-1 inline-flex items-center gap-1 rounded-md border border-border bg-card px-2 py-0.5 text-[11.5px] font-medium text-muted-foreground hover:text-foreground"
              @click="jumpBreadcrumb(subpathSegments.length - 2)"
            >
              <ArrowLeft class="size-3" />上级
            </button>
            <button class="font-medium text-primary hover:underline" @click="jumpBreadcrumb(-1)">
              {{ selected.urlPath }}
            </button>
            <template v-for="(seg, idx) in subpathSegments" :key="idx">
              <ChevronRight class="size-3.5 text-muted-foreground" />
              <button class="font-medium text-foreground hover:text-primary" @click="jumpBreadcrumb(idx)">
                {{ seg }}
              </button>
            </template>
            <span v-if="previewData" class="ml-auto text-[11.5px] tabular text-muted-foreground">
              共 {{ previewData.totalItems }} 项{{ previewData.truncated ? '（仅显示前 150 项）' : '' }}
            </span>
          </div>

          <div v-if="previewLoading" class="space-y-2 p-5">
            <div v-for="n in 4" :key="n" class="shimmer h-9 rounded-lg"></div>
          </div>

          <div v-else-if="previewError" class="p-6 text-center text-[13px] text-destructive">
            {{ previewError }}
          </div>

          <div v-else-if="!previewData?.entries?.length" class="p-8 text-center text-[13px] text-muted-foreground">
            此文件夹当前为空
          </div>

          <div v-else class="divide-y divide-border/60">
            <div
              v-for="item in previewData.entries"
              :key="item.name"
              class="flex items-center gap-3 px-5 py-2.5 text-[13px] transition-colors hover:bg-secondary/35"
              :class="!item.listVisible && 'opacity-65'"
            >
              <button
                v-if="item.isDir"
                class="flex min-w-0 flex-1 items-center gap-2.5 text-left font-medium text-foreground hover:text-primary"
                @click="enterFolder(item.name)"
              >
                <Folder class="size-4 shrink-0 text-primary" />
                <span class="truncate">{{ item.name }}</span>
              </button>
              <div v-else class="flex min-w-0 flex-1 items-center gap-2.5">
                <FileText class="size-4 shrink-0 text-muted-foreground" />
                <span class="truncate font-medium text-foreground" :class="!item.listVisible && 'line-through'">{{ item.name }}</span>
              </div>

              <span class="hidden w-[90px] text-right font-mono text-[12px] tabular text-muted-foreground sm:block">
                {{ item.isDir ? '目录' : formatBytes(item.size) }}
              </span>
              <span class="hidden w-[130px] text-right font-mono text-[12px] tabular text-muted-foreground md:block">
                {{ item.modified }}
              </span>

              <div class="w-[155px] shrink-0 text-right" :title="item.ruleReason || undefined">
                <Badge v-if="!item.listVisible" variant="neutral">
                  <EyeOff class="size-3" />已隐藏 (404)
                </Badge>
                <Badge v-else-if="!item.canRead" variant="warning">
                  <Ban class="size-3" />禁止读取
                </Badge>
                <Badge v-else-if="!item.canWrite && !selected.readOnly" variant="danger">
                  <ShieldAlert class="size-3" />禁止写入
                </Badge>
                <Badge v-else variant="success">正常可见</Badge>
              </div>
            </div>
          </div>
        </section>

        <div class="flex items-start gap-2.5 rounded-2xl border border-border bg-secondary/30 px-4 py-3 text-[13px] text-muted-foreground">
          <HardDrive class="mt-0.5 size-4 shrink-0 text-primary" />
          <span>支持任意本地盘符（C:、D:、E:）及 UNC 网络路径（\\服务器\共享）。如果文件夹被移动或磁盘离线，客户端会收到 503 提示且工作台将标注路径异常。</span>
        </div>
      </div>
    </div>

    <!-- Create / Edit Dialog -->
    <DialogRoot :open="dialogOpen" @update:open="(v) => { if (!v) dialogOpen = false }">
      <DialogOverlay />
      <DialogContent :title="editing ? '编辑共享目录' : '添加共享目录'" :description="editing ? '修改目录映射、路径或操作权限' : '选择本地文件夹并指定它在 WebDAV 中的 URL 路径'">
        <form class="flex flex-col gap-4" @submit.prevent="saveMount">
          <div class="flex flex-col gap-1.5">
            <Label for="mount-local">本地文件夹 <span class="text-destructive">*</span></Label>
            <div class="flex gap-2">
              <Input id="mount-local" v-model="form.localPath" :class="cn(inputClass, 'font-mono text-[13.5px]')" placeholder="例如 C:\Share 或 D:\Media" @blur="verifyPath" />
              <Button variant="outline" type="button" @click="browse"><FolderOpen class="size-3.5" />浏览</Button>
            </div>
            <div class="flex min-h-[18px] items-center gap-1.5 text-[12.5px]" :class="pathCheck ? (pathCheck.exists && pathCheck.isDir ? (pathCheck.writable ? 'text-success' : 'text-warning') : 'text-destructive') : 'text-muted-foreground'">
              <Loader2 v-if="pathChecking" class="size-3 animate-spin" />
              <template v-else-if="pathCheck">
                <CircleCheck v-if="pathCheck.exists && pathCheck.isDir" class="size-3" />
                <CircleX v-else class="size-3" />
                {{ pathCheck.message }}
              </template>
              <template v-else>支持任意本地磁盘与 UNC 网络路径</template>
            </div>
          </div>

          <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div class="flex flex-col gap-1.5">
              <Label for="mount-name">显示名称</Label>
              <Input id="mount-name" v-model="form.name" maxlength="64" placeholder="例如 设计资产库（可选）" />
            </div>
            <div class="flex flex-col gap-1.5">
              <Label for="mount-url">URL 路径 <span class="text-destructive">*</span></Label>
              <Input id="mount-url" v-model="form.urlPath" :class="cn(inputClass, 'font-mono text-[13.5px]')" placeholder="/diskC" />
              <div class="text-[12px] text-muted-foreground">仅字母、数字、-、_，如 /design</div>
            </div>
          </div>

          <div class="flex flex-col gap-2.5 rounded-xl border border-border bg-secondary/30 p-3.5">
            <div class="flex items-center justify-between">
              <div>
                <div class="text-[13.5px] font-medium">只读挂载</div>
                <div class="text-[12px] text-muted-foreground">开启后所有客户端均只能浏览和下载</div>
              </div>
              <Switch aria-label="只读挂载" v-model="form.readOnly" />
            </div>
            <div v-if="!form.readOnly" class="grid grid-cols-2 gap-x-4 gap-y-2 border-t border-border/70 pt-2.5 sm:grid-cols-3">
              <label class="flex cursor-pointer items-center gap-2 text-[13px]"><Checkbox v-model="form.permissions.upload" />上传 / 修改</label>
              <label class="flex cursor-pointer items-center gap-2 text-[13px]"><Checkbox v-model="form.permissions.mkcol" />新建目录</label>
              <label class="flex cursor-pointer items-center gap-2 text-[13px]"><Checkbox v-model="form.permissions.delete" />删除</label>
              <label class="flex cursor-pointer items-center gap-2 text-[13px]"><Checkbox v-model="form.permissions.move" />移动 / 重命名</label>
              <label class="flex cursor-pointer items-center gap-2 text-[13px]"><Checkbox v-model="form.permissions.copy" />复制</label>
            </div>
          </div>

          <div class="flex items-center justify-between">
            <div>
              <div class="text-[13.5px] font-medium">立即启用此目录</div>
              <div class="text-[12px] text-muted-foreground">停用后客户端访问将返回 404</div>
            </div>
            <Switch aria-label="启用挂载点" v-model="form.enabled" />
          </div>

          <div v-if="formError" role="alert" class="flex items-center gap-2 rounded-xl border border-destructive/25 bg-destructive/10 px-3 py-2 text-[13px] text-destructive">
            <AlertTriangle class="size-3.5 shrink-0" />{{ formError }}
          </div>
        </form>
        <template #footer>
          <Button variant="outline" @click="dialogOpen = false">取消</Button>
          <Button :loading="saving" @click="saveMount"><Save class="size-3.5" />{{ editing ? '保存修改' : '添加目录' }}</Button>
        </template>
      </DialogContent>
    </DialogRoot>

    <ConfirmDialog
      :open="!!confirmDelete"
      :title="`删除共享目录「${confirmDelete?.name || confirmDelete?.urlPath || ''}」？`"
      description="删除后客户端将无法通过该路径访问，作用于此目录的后缀规则也会一并清理（不会删除本地磁盘上的真实文件）。"
      confirm-text="删除目录"
      destructive
      :loading="deleting"
      @update:open="(v) => { if (!v) confirmDelete = null }"
      @confirm="doDelete"
    />
  </div>
</template>
