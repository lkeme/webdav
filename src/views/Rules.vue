<script setup>
import { ref, computed, watch, onBeforeUnmount } from 'vue';
import { useRoute, useRouter } from 'vue-router';
import { toast } from 'vue-sonner';
import {
  Plus, Search, X, ShieldCheck, ShieldAlert, EyeOff, Ban, Pencil, Trash2,
  Save, Sparkles, CircleCheck, CircleX, FlaskConical, Globe, User as UserIcon,
  FolderTree, Layers, Info, Eye, Download, Upload,
} from '@lucide/vue';
import { api } from '@/api';
import { appConfig, setConfig } from '@/store';
import { cn } from '@/lib/utils';
import Button from '@/components/ui/Button.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import Badge from '@/components/ui/Badge.vue';
import EmptyState from '@/components/ui/EmptyState.vue';
import Select from '@/components/ui/Select.vue';
import DialogRoot from '@/components/ui/DialogRoot.vue';
import DialogOverlay from '@/components/ui/DialogOverlay.vue';
import DialogContent from '@/components/ui/DialogContent.vue';
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue';
import { inputClass } from '@/lib/cn';

const emit = defineEmits(['config-changed']);
const route = useRoute();
const router = useRouter();
const pendingRule = ref('');

const actionMeta = {
  hide: { label: '隐藏', icon: EyeOff, variant: 'neutral', desc: '目录列表中不可见，直接访问返回 404 并禁止写入' },
  denyRead: { label: '禁止读取', icon: Ban, variant: 'warning', desc: '列表中可见，但读取或下载返回 403' },
  denyWrite: { label: '禁止写入', icon: ShieldAlert, variant: 'danger', desc: '可正常读取，但上传、修改、删除与重命名返回 403' },
  denyAll: { label: '禁止读写', icon: ShieldCheck, variant: 'danger', desc: '列表中可能保留或拦截，读取与写入全部返回 403' },
};
const scopeMeta = {
  global: { label: '全局', icon: Globe },
  mount: { label: '目录', icon: FolderTree },
  user: { label: '账号', icon: UserIcon },
};

const query = ref('');
const actionFilter = ref('all');
const catalogOpen = ref(false);
const catalogScope = ref('global');
const catalogScopeId = ref('');
const catalogLoading = ref(false);

const dialogOpen = ref(false);
const editing = ref(null);
const form = ref({ pattern: '', action: 'hide', scope: 'global', scopeId: '', enabled: true, note: '' });
const formError = ref('');
const saving = ref(false);

const confirmDelete = ref(null);
const deleting = ref(false);

// Full-pipeline Simulator
const sim = ref({ filename: 'draft-report.tmp', mountId: '', userId: '' });
const simRunning = ref(false);
const simResult = ref(null);

const rules = computed(() => appConfig.value?.extRules || []);
const mounts = computed(() => appConfig.value?.mounts || []);
const users = computed(() => appConfig.value?.users || []);

const mountOptions = computed(() => [
  { value: '', label: '任意目录（仅测试全局）' },
  ...mounts.value.map((m) => ({ value: m.id, label: m.name || m.urlPath, hint: m.urlPath })),
]);
const userOptions = computed(() => [
  { value: '', label: '任意账号（含匿名）' },
  ...users.value.map((u) => ({ value: u.id, label: u.username })),
]);

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  return rules.value.filter((r) => {
    if (actionFilter.value !== 'all' && r.action !== actionFilter.value) return false;
    if (!q) return true;
    return r.pattern.toLowerCase().includes(q) || scopeText(r).toLowerCase().includes(q) || (r.note || '').toLowerCase().includes(q);
  });
});

const counts = computed(() => {
  const c = { all: rules.value.length, hide: 0, denyRead: 0, denyWrite: 0, denyAll: 0 };
  for (const r of rules.value) c[r.action] = (c[r.action] || 0) + 1;
  return c;
});

function scopeText(row) {
  if (row.scope === 'global') return '全局生效';
  if (row.scope === 'mount') {
    const m = mounts.value.find((x) => x.id === row.scopeId);
    return m ? (m.name || m.urlPath) : (row.scopeId || '未知目录');
  }
  const u = users.value.find((x) => x.id === row.scopeId);
  return u ? u.username : (row.scopeId || '未知账号');
}

let simTimer = null;
let simVer = 0;
onBeforeUnmount(() => { clearTimeout(simTimer); simVer++; });

async function runSimulation() {
  const ver = ++simVer;
  const f = sim.value.filename.trim();
  if (!f) { simResult.value = null; return; }
  simRunning.value = true;
  try {
    const res = await api.evaluateRulesPreview(f, sim.value.mountId || null, sim.value.userId || null);
    if (ver === simVer) simResult.value = res;
  } catch (_) {
    if (ver === simVer) simResult.value = null;
  } finally {
    if (ver === simVer) simRunning.value = false;
  }
}

watch(
  [sim, rules],
  () => {
    clearTimeout(simTimer);
    simTimer = setTimeout(runSimulation, 150);
  },
  { deep: true, immediate: true }
);

function openCreate() {
  editing.value = null;
  form.value = { pattern: '', action: 'hide', scope: 'global', scopeId: '', enabled: true, note: '' };
  formError.value = '';
  dialogOpen.value = true;
}

function openEdit(r) {
  editing.value = r;
  form.value = {
    pattern: r.pattern,
    action: r.action,
    scope: r.scope,
    scopeId: r.scopeId || '',
    enabled: r.enabled,
    note: r.note || '',
  };
  formError.value = '';
  dialogOpen.value = true;
}

async function saveRule() {
  formError.value = '';
  if (!form.value.pattern.trim()) { formError.value = '请输入匹配模式'; return; }
  if (form.value.scope !== 'global' && !form.value.scopeId) {
    formError.value = form.value.scope === 'mount' ? '请选择共享目录' : '请选择访问账号';
    return;
  }
  saving.value = true;
  try {
    const args = {
      id: editing.value ? editing.value.id : null,
      pattern: form.value.pattern.trim(),
      action: form.value.action,
      scope: form.value.scope,
      scopeId: form.value.scope === 'global' ? null : form.value.scopeId,
      enabled: form.value.enabled,
      note: form.value.note,
    };
    const cfg = editing.value ? await api.updateRule(args) : await api.addRule(args);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success(editing.value ? '规则已更新' : '规则已添加', { description: args.pattern });
    dialogOpen.value = false;
  } catch (e) {
    formError.value = String(e?.message || e).replace(/^Error:\s*/, '');
  } finally {
    saving.value = false;
  }
}

async function toggleRule(r, val) {
  if (pendingRule.value) return;
  pendingRule.value = r.id;
  try {
    const cfg = await api.toggleRule(r.id, val);
    setConfig(cfg);
    emit('config-changed', cfg);
  } catch (e) {
    toast.error('操作失败', { description: String(e?.message || e) });
  } finally { pendingRule.value = ''; }
}

async function doDelete() {
  if (!confirmDelete.value) return;
  deleting.value = true;
  try {
    const pattern = confirmDelete.value.pattern;
    const cfg = await api.deleteRule(confirmDelete.value.id);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success('规则已删除', { description: pattern });
    confirmDelete.value = null;
  } catch (e) {
    toast.error('删除失败', { description: String(e?.message || e) });
  } finally {
    deleting.value = false;
  }
}

const templates = ref([]);
async function openCatalog() {
  try {
    templates.value = await api.getTemplates();
    catalogScope.value = 'global';
    catalogScopeId.value = '';
    catalogOpen.value = true;
  } catch (e) {
    toast.error('加载模板失败', { description: String(e?.message || e) });
  }
}

async function applyTemplate(tpl) {
  if (catalogScope.value !== 'global' && !catalogScopeId.value) { toast.warning('请先选择作用对象'); return; }
  catalogLoading.value = true;
  try {
    const cfg = await api.addRuleFromTemplate(tpl.id, catalogScope.value, catalogScope.value === 'global' ? null : catalogScopeId.value);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success(`已应用「${tpl.name}」规则包`);
    catalogOpen.value = false;
  } catch (e) {
    toast.error('添加模板失败', { description: String(e?.message || e).replace(/^Error:\s*/, '') });
  } finally {
    catalogLoading.value = false;
  }
}

watch(() => route.query.id, (id) => {
  if (!id) return;
  const rule = rules.value.find((r) => r.id === id);
  if (rule) {
    openEdit(rule);
    sim.value.filename = rule.pattern.replace('*', 'sample');
  }
}, { immediate: true });

watch(dialogOpen, (open) => {
  if (!open && route.query.id) {
    const q = { ...route.query };
    delete q.id;
    router.replace({ query: q });
  }
});
</script>

<template>
  <div class="scroll-area h-full">
    <div class="mx-auto max-w-[1260px] space-y-6 px-5 py-6 sm:px-8 sm:py-7">
      <!-- Page Header -->
      <header class="flex flex-wrap items-end justify-between gap-4">
        <div>
          <span class="mono text-[11px] font-semibold tracking-[0.16em] text-primary uppercase">Access Policy</span>
          <h1 class="mt-1 text-[26px] font-semibold tracking-tight">文件规则</h1>
          <p class="mt-1 text-[13.5px] text-muted-foreground">
            按文件名或后缀通配符（*、?）实时隐藏临时文件、拦截下载或禁止上传，无需重启服务。
          </p>
        </div>
        <div class="flex items-center gap-2">
          <Button variant="outline" size="sm" @click="openCatalog"><Sparkles class="size-3.5" />预设规则包</Button>
          <Button size="sm" @click="openCreate"><Plus class="size-3.5" />新建规则</Button>
        </div>
      </header>

      <!-- Filter Toolbar -->
      <div class="flex flex-wrap items-center justify-between gap-3">
        <div class="inline-flex flex-wrap items-center gap-1 rounded-xl bg-secondary/80 p-1 text-[13px]">
          <button
            v-for="opt in [
              { key: 'all', label: '全部', count: counts.all },
              { key: 'hide', label: '隐藏', count: counts.hide },
              { key: 'denyRead', label: '禁止读取', count: counts.denyRead },
              { key: 'denyWrite', label: '禁止写入', count: counts.denyWrite },
              { key: 'denyAll', label: '禁止读写', count: counts.denyAll },
            ]"
            :key="opt.key"
            :class="cn(
              'inline-flex h-7.5 items-center gap-1.5 rounded-lg px-3 font-medium transition-all',
              actionFilter === opt.key ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground'
            )"
            @click="actionFilter = opt.key"
          >
            {{ opt.label }}
            <span class="text-[11.5px] tabular opacity-65">{{ opt.count }}</span>
          </button>
        </div>

        <div class="relative w-full sm:w-[260px]">
          <Search class="pointer-events-none absolute left-3 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground/70" />
          <input
            v-model="query"
            :class="cn(inputClass, 'h-9 pl-8 pr-8 text-[13px]')"
            aria-label="搜索匹配模式或备注"
            placeholder="搜索模式、范围或备注…"
            @keydown.esc="query = ''"
          />
          <button v-if="query" class="absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground" aria-label="清除搜索" @click="query = ''">
            <X class="size-3.5" />
          </button>
        </div>
      </div>

      <!-- Main Split -->
      <div class="grid grid-cols-1 gap-6 xl:grid-cols-[minmax(0,1.55fr)_minmax(320px,1fr)]">
        <!-- Rule List -->
        <section class="surface-card overflow-hidden">
          <div v-if="rules.length && filtered.length" class="divide-y divide-border/70">
            <div
              v-for="r in filtered"
              :key="r.id"
              :class="cn(
                'flex flex-wrap items-center gap-3 px-5 py-3.5 transition-colors hover:bg-secondary/35',
                !r.enabled && 'opacity-60'
              )"
            >
              <code class="mono inline-flex h-7 shrink-0 items-center rounded-lg border border-border bg-secondary/60 px-2.5 text-[13px] font-semibold text-foreground">
                {{ r.pattern }}
              </code>

              <Badge :variant="actionMeta[r.action]?.variant || 'neutral'" class="shrink-0">
                <component :is="actionMeta[r.action]?.icon || EyeOff" class="size-3" />
                {{ actionMeta[r.action]?.label || r.action }}
              </Badge>

              <div class="flex min-w-0 flex-1 items-center gap-1.5 text-[13px] text-muted-foreground">
                <component :is="scopeMeta[r.scope]?.icon || Globe" class="size-3.5 shrink-0" />
                <span class="truncate font-medium text-foreground/85">{{ scopeText(r) }}</span>
                <span v-if="r.note" class="hidden truncate text-[12.5px] sm:inline">· {{ r.note }}</span>
              </div>

              <div class="flex shrink-0 items-center gap-1.5">
                <Switch :aria-label="`启用规则 ${r.pattern}`" :disabled="!!pendingRule" :model-value="r.enabled" @change="(v) => toggleRule(r, v)" />
                <button
                  class="inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
                  title="编辑规则"
                  @click="openEdit(r)"
                >
                  <Pencil class="size-3.5" />
                </button>
                <button
                  class="inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-destructive/10 hover:text-destructive"
                  title="删除规则"
                  @click="confirmDelete = r"
                >
                  <Trash2 class="size-3.5" />
                </button>
              </div>
            </div>
          </div>

          <EmptyState
            v-else-if="!rules.length"
            :icon="ShieldCheck"
            title="还没有文件过滤规则"
            description="可以隐藏临时缓存文件、屏蔽系统索引文件，或禁止客户端上传可执行文件。"
          >
            <template #action>
              <div class="flex gap-2">
                <Button size="sm" @click="openCreate"><Plus class="size-3.5" />新建规则</Button>
                <Button variant="outline" size="sm" @click="openCatalog"><Sparkles class="size-3.5" />使用预设模板</Button>
              </div>
            </template>
          </EmptyState>

          <EmptyState v-else :icon="Search" title="没有匹配的规则" description="尝试调整筛选动作或清除搜索词。">
            <template #action><Button variant="outline" size="sm" @click="query = ''; actionFilter = 'all'">重置筛选</Button></template>
          </EmptyState>
        </section>

        <!-- Right Simulator & Reference -->
        <div class="space-y-5">
          <!-- Full-Pipeline Simulator -->
          <section class="surface-card p-5">
            <div class="flex items-center gap-2">
              <span class="flex size-8 items-center justify-center rounded-xl bg-accent text-primary">
                <FlaskConical class="size-4" />
              </span>
              <div>
                <h2 class="text-[15px] font-semibold">实时规则仿真器</h2>
                <p class="text-[12px] text-muted-foreground">输入任意文件名，模拟客户端实际访问结果</p>
              </div>
            </div>

            <div class="mt-4 space-y-3">
              <div class="flex flex-col gap-1.5">
                <Label for="sim-filename">测试文件名</Label>
                <Input id="sim-filename" v-model="sim.filename" :class="cn(inputClass, 'font-mono text-[13px]')" placeholder="例如 report.tmp / setup.exe / .DS_Store" />
              </div>

              <div class="flex flex-wrap items-center gap-1.5 text-[11.5px] text-muted-foreground">
                <span>快捷测试：</span>
                <button
                  v-for="sample in ['draft.tmp', 'setup.exe', 'hero.psd', '.DS_Store', 'notes.md']"
                  :key="sample"
                  class="mono rounded-md border border-border bg-secondary/50 px-1.5 py-0.5 text-foreground/80 transition-colors hover:border-primary/40 hover:text-primary"
                  @click="sim.filename = sample"
                >
                  {{ sample }}
                </button>
              </div>

              <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                <div class="flex flex-col gap-1">
                  <Label class="text-[12px]">目录上下文</Label>
                  <Select v-model="sim.mountId" :options="mountOptions" size="sm" aria-label="选择测试目录" />
                </div>
                <div class="flex flex-col gap-1">
                  <Label class="text-[12px]">账号上下文</Label>
                  <Select v-model="sim.userId" :options="userOptions" size="sm" aria-label="选择测试账号" />
                </div>
              </div>

              <!-- Simulation Verdict -->
              <div v-if="simResult" class="mt-2 rounded-xl border border-border bg-secondary/30 p-3.5 space-y-3">
                <div class="grid grid-cols-3 gap-2 text-center text-[12px]">
                  <div class="rounded-lg border border-border bg-card p-2">
                    <div class="flex items-center justify-center gap-1 text-muted-foreground"><Eye class="size-3" />列表</div>
                    <div class="mt-1 font-semibold" :class="simResult.listVisible ? 'text-success' : 'text-warning'">
                      {{ simResult.listVisible ? '可见' : '隐藏' }}
                    </div>
                  </div>
                  <div class="rounded-lg border border-border bg-card p-2">
                    <div class="flex items-center justify-center gap-1 text-muted-foreground"><Download class="size-3" />读取</div>
                    <div class="mt-1 font-semibold tabular" :class="simResult.canRead ? 'text-success' : 'text-destructive'">
                      {{ simResult.canRead ? '允许' : '拒绝' }} ({{ simResult.httpStatusRead }})
                    </div>
                  </div>
                  <div class="rounded-lg border border-border bg-card p-2">
                    <div class="flex items-center justify-center gap-1 text-muted-foreground"><Upload class="size-3" />写入</div>
                    <div class="mt-1 font-semibold tabular" :class="simResult.canWrite ? 'text-success' : 'text-destructive'">
                      {{ simResult.canWrite ? '允许' : '拒绝' }} ({{ simResult.httpStatusWrite }})
                    </div>
                  </div>
                </div>

                <div v-if="simResult.hiddenByDotRule" class="flex items-center gap-2 text-[12.5px] text-warning">
                  <Info class="size-3.5 shrink-0" />命中系统设置：隐藏以「.」开头的文件
                </div>
                <div v-else-if="simResult.matchedRules.length" class="space-y-1.5">
                  <div class="text-[11.5px] font-medium text-muted-foreground">命中的启用规则：</div>
                  <div v-for="mr in simResult.matchedRules" :key="mr.id" class="flex items-center justify-between rounded-lg border border-border bg-card px-2.5 py-1.5 text-[12px]">
                    <code class="mono font-semibold">{{ mr.pattern }}</code>
                    <Badge :variant="actionMeta[mr.action]?.variant || 'neutral'">{{ actionMeta[mr.action]?.label }}</Badge>
                  </div>
                </div>
                <div v-else class="flex items-center gap-2 text-[12.5px] text-success">
                  <CircleCheck class="size-3.5 shrink-0" />未命中拦截规则，文件可正常浏览与读写
                </div>
              </div>
            </div>
          </section>

          <!-- Action Reference -->
          <section class="surface-card p-5">
            <h2 class="text-[14.5px] font-semibold">策略动作说明</h2>
            <ul class="mt-3 space-y-2.5">
              <li v-for="(m, key) in actionMeta" :key="key" class="flex items-start gap-2.5 text-[12.5px] leading-relaxed">
                <Badge :variant="m.variant" class="mt-0.5 shrink-0"><component :is="m.icon" class="size-3" />{{ m.label }}</Badge>
                <span class="text-muted-foreground">{{ m.desc }}</span>
              </li>
            </ul>
          </section>
        </div>
      </div>
    </div>

    <!-- Rule Create / Edit Dialog -->
    <DialogRoot :open="dialogOpen" @update:open="(v) => { if (!v) dialogOpen = false }">
      <DialogOverlay />
      <DialogContent :title="editing ? '编辑规则' : '新建文件规则'" description="定义匹配模式、拦截动作与作用范围">
        <form class="flex flex-col gap-4" @submit.prevent="saveRule">
          <div class="flex flex-col gap-1.5">
            <Label for="rule-pattern">匹配模式 <span class="text-destructive">*</span></Label>
            <Input id="rule-pattern" v-model="form.pattern" :class="cn(inputClass, 'font-mono text-[13.5px]')" placeholder="例如 *.tmp、*.exe、~$*、Thumbs.db" />
            <div class="text-[12px] text-muted-foreground">匹配不区分大小写；支持 *（任意字符）与 ?（单个字符）</div>
          </div>

          <div class="flex flex-col gap-1.5">
            <Label>处理动作 <span class="text-destructive">*</span></Label>
            <div class="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <button
                v-for="(m, key) in actionMeta"
                :key="key"
                type="button"
                :class="cn(
                  'flex items-start gap-2.5 rounded-xl border p-3 text-left transition-all',
                  form.action === key ? 'border-primary bg-accent text-accent-foreground' : 'border-border bg-card hover:bg-secondary/50'
                )"
                @click="form.action = key"
              >
                <component :is="m.icon" class="mt-0.5 size-4 shrink-0" />
                <span>
                  <span class="block text-[13.5px] font-semibold">{{ m.label }}</span>
                  <span class="mt-0.5 block text-[11.5px] leading-snug text-muted-foreground">{{ m.desc }}</span>
                </span>
              </button>
            </div>
          </div>

          <div class="flex flex-col gap-1.5">
            <Label>作用范围</Label>
            <div class="inline-flex self-start rounded-xl bg-secondary/75 p-1 text-[13px]">
              <button
                v-for="(m, key) in scopeMeta"
                :key="key"
                type="button"
                :class="cn('inline-flex items-center gap-1.5 rounded-lg px-3 py-1 font-medium transition-all', form.scope === key ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground')"
                @click="form.scope = key; form.scopeId = ''"
              >
                <component :is="m.icon" class="size-3.5" />{{ m.label }}
              </button>
            </div>
          </div>

          <div v-if="form.scope === 'mount'" class="flex flex-col gap-1.5">
            <Label>选择共享目录 <span class="text-destructive">*</span></Label>
            <Select v-model="form.scopeId" :options="mounts.map((m) => ({ value: m.id, label: m.name || m.urlPath, hint: m.urlPath }))" placeholder="请选择共享目录" searchable />
          </div>
          <div v-if="form.scope === 'user'" class="flex flex-col gap-1.5">
            <Label>选择访问账号 <span class="text-destructive">*</span></Label>
            <Select v-model="form.scopeId" :options="users.map((u) => ({ value: u.id, label: u.username, hint: u.readOnly ? '只读' : '读写' }))" placeholder="请选择访问账号" searchable />
          </div>

          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div class="flex flex-col gap-1.5">
              <Label for="rule-note">备注说明</Label>
              <Input id="rule-note" v-model="form.note" maxlength="100" placeholder="可选用途说明" />
            </div>
            <div class="flex flex-col gap-1.5">
              <Label>启用状态</Label>
              <div class="flex h-9 items-center gap-2 rounded-xl border border-input bg-card px-3">
                <Switch aria-label="启用新规则" v-model="form.enabled" />
                <span class="text-[13px]">{{ form.enabled ? '立即生效' : '暂不启用' }}</span>
              </div>
            </div>
          </div>

          <div v-if="formError" class="flex items-center gap-2 rounded-xl border border-destructive/25 bg-destructive/10 px-3 py-2 text-[13px] text-destructive">
            <CircleX class="size-3.5 shrink-0" />{{ formError }}
          </div>
        </form>
        <template #footer>
          <Button variant="outline" @click="dialogOpen = false">取消</Button>
          <Button :loading="saving" @click="saveRule"><Save class="size-3.5" />{{ editing ? '保存修改' : '创建规则' }}</Button>
        </template>
      </DialogContent>
    </DialogRoot>

    <!-- Templates Catalog -->
    <DialogRoot :open="catalogOpen" @update:open="(v) => { if (!v) catalogOpen = false }">
      <DialogOverlay />
      <DialogContent title="预设规则包" description="选择一组常用场景规则，一键添加到指定作用范围" width="640px">
        <div class="flex flex-col gap-4">
          <div class="flex flex-wrap items-end gap-3">
            <div class="flex flex-col gap-1.5">
              <Label>应用范围</Label>
              <div class="inline-flex rounded-xl bg-secondary/75 p-1 text-[13px]">
                <button
                  v-for="(m, key) in scopeMeta"
                  :key="key"
                  type="button"
                  :class="cn('inline-flex items-center gap-1.5 rounded-lg px-3 py-1 font-medium transition-all', catalogScope === key ? 'bg-card text-foreground shadow-2xs' : 'text-muted-foreground hover:text-foreground')"
                  @click="catalogScope = key; catalogScopeId = ''"
                ><component :is="m.icon" class="size-3.5" />{{ m.label }}</button>
              </div>
            </div>
            <div v-if="catalogScope === 'mount'" class="min-w-[180px] flex-1">
              <Select v-model="catalogScopeId" :options="mounts.map((m) => ({ value: m.id, label: m.name || m.urlPath, hint: m.urlPath }))" placeholder="选择目录" searchable />
            </div>
            <div v-if="catalogScope === 'user'" class="min-w-[180px] flex-1">
              <Select v-model="catalogScopeId" :options="users.map((u) => ({ value: u.id, label: u.username }))" placeholder="选择账号" searchable />
            </div>
          </div>

          <div class="space-y-2.5">
            <div
              v-for="t in templates"
              :key="t.id"
              class="flex items-start gap-3.5 rounded-xl border border-border bg-card p-3.5 transition-colors hover:border-primary/35"
            >
              <span class="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent text-primary">
                <Layers class="size-4" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="text-[14px] font-semibold">{{ t.name }}</span>
                  <Badge :variant="actionMeta[t.action]?.variant || 'neutral'">{{ actionMeta[t.action]?.label }}</Badge>
                </div>
                <div class="mt-0.5 text-[12.5px] text-muted-foreground">{{ t.description }}</div>
                <div class="mt-2 flex flex-wrap gap-1.5">
                  <code v-for="p in t.patterns" :key="p" class="mono rounded-md border border-border bg-secondary/60 px-1.5 py-0.5 text-[11.5px]">{{ p }}</code>
                </div>
              </div>
              <Button size="sm" :disabled="catalogLoading" @click="applyTemplate(t)"><Plus class="size-3.5" />应用</Button>
            </div>
          </div>
        </div>
        <template #footer>
          <Button variant="outline" @click="catalogOpen = false">关闭</Button>
        </template>
      </DialogContent>
    </DialogRoot>

    <ConfirmDialog
      :open="!!confirmDelete"
      :title="`删除规则「${confirmDelete?.pattern || ''}」？`"
      description="删除后该模式将不再被拦截或隐藏，并立即生效。"
      confirm-text="删除规则"
      destructive
      :loading="deleting"
      @update:open="(v) => { if (!v) confirmDelete = null }"
      @confirm="doDelete"
    />
  </div>
</template>
