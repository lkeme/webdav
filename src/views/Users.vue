<script setup>
import { ref, computed, onMounted } from 'vue';
import { toast } from 'vue-sonner';
import {
  ArrowLeft, Plus, Search, KeyRound, Pencil, Trash2, ShieldCheck,
  Eye, EyeOff, X, Users as UsersIcon, CircleCheck, CircleSlash, Save,
  FolderTree, Lock, Check, Wand2, Copy, Unlock, ShieldAlert,
} from '@lucide/vue';
import { api } from '@/api';
import { appConfig, setConfig } from '@/store';
import { cn } from '@/lib/utils';
import { generateStrongPassword } from '@/lib/format';
import { useObjectNavigation } from '@/lib/objectNavigation';
import Button from '@/components/ui/Button.vue';
import Input from '@/components/ui/Input.vue';
import Label from '@/components/ui/Label.vue';
import Switch from '@/components/ui/Switch.vue';
import Checkbox from '@/components/ui/Checkbox.vue';
import Badge from '@/components/ui/Badge.vue';
import EmptyState from '@/components/ui/EmptyState.vue';
import DialogRoot from '@/components/ui/DialogRoot.vue';
import DialogOverlay from '@/components/ui/DialogOverlay.vue';
import DialogContent from '@/components/ui/DialogContent.vue';
import ConfirmDialog from '@/components/ui/ConfirmDialog.vue';
import { inputClass } from '@/lib/cn';

const emit = defineEmits(['config-changed']);

const query = ref('');
const searchRef = ref(null);
const lockouts = ref([]);

const dialogOpen = ref(false);
const editing = ref(null);
const form = ref({ username: '', password: '', readOnly: false, enabled: true, mounts: ['*'] });
const formError = ref('');
const saving = ref(false);
const toggling = ref(false);
const showPwd = ref(false);

const pwdOpen = ref(false);
const pwdTarget = ref(null);
const newPwd = ref({ password: '', confirm: '' });
const pwdError = ref('');
const pwdSaving = ref(false);

const confirmDelete = ref(null);
const deleting = ref(false);

const users = computed(() => appConfig.value?.users || []);
const mounts = computed(() => appConfig.value?.mounts || []);
const policy = computed(() => appConfig.value?.server?.auth?.passwordPolicy || { minLength: 8, requireLetter: true, requireDigit: true });

const { selectedId, backToList } = useObjectNavigation(users, openCreate);

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return users.value;
  return users.value.filter((u) =>
    u.username.toLowerCase().includes(q) || mountSummary(u).toLowerCase().includes(q)
  );
});
const selected = computed(() => users.value.find((u) => u.id === selectedId.value) || null);

const lockoutMap = computed(() => {
  const m = {};
  for (const l of lockouts.value) m[l.username.toLowerCase()] = l;
  return m;
});

function passwordChecks(pwd) {
  const p = pwd || '';
  return [
    { label: `长度至少 ${policy.value.minLength} 位`, ok: p.length >= policy.value.minLength },
    ...(policy.value.requireLetter ? [{ label: '包含字母', ok: /[a-zA-Z]/.test(p) }] : []),
    ...(policy.value.requireDigit ? [{ label: '包含数字', ok: /\d/.test(p) }] : []),
  ];
}

async function loadLockouts() {
  try { lockouts.value = await api.getLockouts(); } catch (_) {}
}

onMounted(loadLockouts);

async function unlockAccount(username) {
  try {
    await api.unlockUser(username);
    toast.success(`已解除账号 ${username} 的登录锁定`);
    await loadLockouts();
  } catch (e) {
    toast.error('解锁失败', { description: String(e?.message || e) });
  }
}

function mountName(id) {
  const m = mounts.value.find((x) => x.id === id);
  return m ? (m.name || m.urlPath) : id;
}

function mountSummary(row) {
  if (row.mounts && row.mounts.includes('*')) return '全部共享目录';
  if (!row.mounts || !row.mounts.length) return '暂无授权目录';
  return row.mounts.map(mountName).join('、');
}

function openCreate() {
  editing.value = null;
  form.value = { username: '', password: '', readOnly: false, enabled: true, mounts: ['*'] };
  formError.value = '';
  showPwd.value = false;
  dialogOpen.value = true;
}

function openEdit(u) {
  editing.value = u;
  form.value = {
    username: u.username,
    password: '',
    readOnly: u.readOnly,
    enabled: u.enabled,
    mounts: Array.isArray(u.mounts) ? [...u.mounts] : ['*'],
  };
  formError.value = '';
  dialogOpen.value = true;
}

function toggleFormMount(id, checked) {
  if (id === '*') {
    form.value.mounts = checked ? ['*'] : [];
    return;
  }
  const set = new Set(form.value.mounts.filter((x) => x !== '*'));
  if (checked) set.add(id); else set.delete(id);
  form.value.mounts = [...set];
}

async function fillGeneratedPwd(target) {
  const pwd = generateStrongPassword(policy.value.minLength);
  if (target === 'create') {
    form.value.password = pwd;
    showPwd.value = true;
  } else {
    newPwd.value.password = pwd;
    newPwd.value.confirm = pwd;
  }
  try {
    await navigator.clipboard.writeText(pwd);
    toast.success('已生成强密码并复制到剪贴板');
  } catch (_) {}
}

async function saveUser() {
  if (saving.value) return;
  formError.value = '';
  const username = form.value.username.trim();
  if (!username) { formError.value = '请输入用户名'; return; }
  if (!editing.value && !form.value.password) { formError.value = '请输入初始密码'; return; }
  saving.value = true;
  try {
    const cfg = editing.value
      ? await api.updateUser({
          id: editing.value.id,
          username,
          readOnly: form.value.readOnly,
          enabled: form.value.enabled,
          mounts: form.value.mounts,
        })
      : await api.addUser({
          username,
          password: form.value.password,
          readOnly: form.value.readOnly,
          enabled: form.value.enabled,
          mounts: form.value.mounts,
        });
    toast.success(editing.value ? '账号已更新' : '账号已创建', { description: username });
    setConfig(cfg);
    emit('config-changed', cfg);
    dialogOpen.value = false;
    const saved = (cfg.users || []).find((u) => u.username === username);
    if (saved) selectedId.value = saved.id;
  } catch (e) {
    formError.value = String(e?.message || e).replace(/^Error:\s*/, '');
  } finally {
    saving.value = false;
  }
}

async function toggleEnabled(u, val) {
  if (toggling.value) return;
  toggling.value = true;
  try {
    const cfg = await api.updateUser({
      id: u.id, username: u.username, readOnly: u.readOnly, enabled: val, mounts: u.mounts,
    });
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success(val ? '账号已启用' : '账号已禁用', { description: u.username });
  } catch (e) {
    toast.error('操作失败', { description: String(e?.message || e) });
  } finally { toggling.value = false; }
}

function openPassword(u) {
  pwdTarget.value = u;
  newPwd.value = { password: '', confirm: '' };
  pwdError.value = '';
  pwdOpen.value = true;
}

async function savePassword() {
  pwdError.value = '';
  if (!newPwd.value.password) { pwdError.value = '请输入新密码'; return; }
  if (newPwd.value.password !== newPwd.value.confirm) { pwdError.value = '两次输入的密码不一致'; return; }
  pwdSaving.value = true;
  try {
    const cfg = await api.setUserPassword(pwdTarget.value.id, newPwd.value.password);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success('密码已修改', { description: pwdTarget.value.username });
    pwdOpen.value = false;
  } catch (e) {
    pwdError.value = String(e?.message || e).replace(/^Error:\s*/, '');
  } finally {
    pwdSaving.value = false;
  }
}

async function doDelete() {
  if (!confirmDelete.value) return;
  deleting.value = true;
  try {
    const name = confirmDelete.value.username;
    const cfg = await api.deleteUser(confirmDelete.value.id);
    setConfig(cfg);
    emit('config-changed', cfg);
    toast.success('账号已删除', { description: name });
    confirmDelete.value = null;
  } catch (e) {
    toast.error('删除失败', { description: String(e?.message || e) });
  } finally {
    deleting.value = false;
  }
}
</script>

<template>
  <div class="flex h-full min-h-0">
    <!-- Left List Rail -->
    <aside
      class="flex w-full shrink-0 flex-col border-r border-border bg-sidebar/55 md:w-[300px]"
      :class="selected ? 'hidden md:flex' : 'flex'"
    >
      <div class="flex items-center justify-between border-b border-border px-4 py-4">
        <div class="flex items-center gap-2">
          <h1 class="text-[16px] font-semibold tracking-tight">访问账号</h1>
          <span class="rounded-md bg-secondary px-1.5 py-0.5 text-[11.5px] font-medium tabular text-muted-foreground">
            {{ users.length }}
          </span>
        </div>
        <Button size="sm" @click="openCreate"><Plus class="size-3.5" />新建</Button>
      </div>

      <div class="p-3">
        <div class="relative">
          <Search class="pointer-events-none absolute left-3 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground/70" />
          <input
            ref="searchRef"
            v-model="query"
            :class="cn(inputClass, 'h-8.5 pl-8 pr-8 text-[13px]')"
            aria-label="搜索用户名或目录"
            placeholder="搜索用户名或授权目录…"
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

      <!-- Locked accounts alert strip -->
      <div v-if="lockouts.length" class="mx-3 mb-2 rounded-xl border border-warning/30 bg-warning/10 p-2.5 text-[12px]">
        <div class="flex items-center gap-1.5 font-semibold text-warning">
          <ShieldAlert class="size-3.5" />{{ lockouts.length }} 个账号因连续输错密码被临时锁定
        </div>
        <div class="mt-1.5 space-y-1">
          <div v-for="l in lockouts" :key="l.username" class="flex items-center justify-between gap-2">
            <span class="mono truncate text-foreground">{{ l.username }}（剩 {{ l.remainingSeconds }}s）</span>
            <button class="font-medium text-primary hover:underline" @click="unlockAccount(l.username)">解锁</button>
          </div>
        </div>
      </div>

      <div class="scroll-area flex-1 space-y-1 px-2.5 pb-4">
        <button
          v-for="u in filtered"
          :key="u.id"
          :aria-pressed="selectedId === u.id"
          :class="cn(
            'group flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-all duration-150',
            selectedId === u.id ? 'bg-accent text-accent-foreground shadow-2xs' : 'hover:bg-secondary/65'
          )"
          @click="selectedId = u.id"
        >
          <span
            :class="cn(
              'flex size-9 shrink-0 items-center justify-center rounded-full text-[13.5px] font-semibold uppercase',
              u.enabled ? 'bg-primary/14 text-primary' : 'bg-secondary text-muted-foreground'
            )"
          >
            {{ u.username.slice(0, 1) }}
          </span>
          <span class="min-w-0 flex-1">
            <span class="flex items-center gap-1.5">
              <span :class="cn('truncate text-[13.5px] font-semibold', !u.enabled && 'text-muted-foreground line-through')">
                {{ u.username }}
              </span>
              <Lock v-if="u.readOnly" class="size-3 text-warning" aria-label="只读" />
              <ShieldAlert v-if="lockoutMap[u.username.toLowerCase()]" class="size-3 text-destructive" aria-label="已锁定" />
            </span>
            <span class="mt-0.5 block truncate text-[11.5px] text-muted-foreground">{{ mountSummary(u) }}</span>
          </span>
          <span :class="cn('size-2 shrink-0 rounded-full', u.enabled ? 'bg-success' : 'bg-muted-foreground/35')"></span>
        </button>

        <EmptyState
          v-if="users.length && !filtered.length"
          :icon="Search"
          title="没有匹配的账号"
          :description="`未找到与「${query}」相关的账号`"
        >
          <template #action><Button variant="outline" size="sm" @click="query = ''">清除筛选</Button></template>
        </EmptyState>
        <EmptyState
          v-else-if="!users.length"
          :icon="UsersIcon"
          title="还没有账号"
          description="创建第一个访问账号，客户端即可使用用户名和密码登录。"
        >
          <template #action><Button size="sm" @click="openCreate"><Plus class="size-3.5" />新建账号</Button></template>
        </EmptyState>
      </div>
    </aside>

    <!-- Right Detail Canvas -->
    <div class="scroll-area min-w-0 flex-1" :class="selected ? 'block' : 'hidden md:block'">
      <div v-if="!selected" class="flex h-full items-center justify-center">
        <EmptyState
          :icon="UsersIcon"
          title="选择或新建访问账号"
          description="在左侧选择账号查看可访问目录、修改密码或管理权限。"
        >
          <template #action><Button size="sm" @click="openCreate"><Plus class="size-3.5" />新建账号</Button></template>
        </EmptyState>
      </div>

      <div v-else class="mx-auto max-w-[880px] space-y-5 px-5 py-6 sm:px-8">
        <button
          class="inline-flex items-center gap-1.5 text-[13px] font-medium text-muted-foreground hover:text-foreground md:hidden"
          @click="backToList"
        >
          <ArrowLeft class="size-3.5" />返回账号列表
        </button>

        <!-- Header Card -->
        <section class="surface-card p-6">
          <div class="flex flex-wrap items-start justify-between gap-4">
            <div class="flex items-start gap-4">
              <span
                :class="cn(
                  'flex size-12 shrink-0 items-center justify-center rounded-2xl text-[18px] font-semibold uppercase',
                  selected.enabled ? 'bg-primary/14 text-primary' : 'bg-secondary text-muted-foreground'
                )"
              >
                {{ selected.username.slice(0, 1) }}
              </span>
              <div>
                <div class="flex flex-wrap items-center gap-2">
                  <h2 class="text-[21px] font-semibold tracking-tight">{{ selected.username }}</h2>
                  <Badge :variant="selected.enabled ? 'success' : 'neutral'">{{ selected.enabled ? '已启用' : '已禁用' }}</Badge>
                  <Badge :variant="selected.readOnly ? 'warning' : 'primary'">{{ selected.readOnly ? '只读' : '可读写' }}</Badge>
                </div>
                <div class="mt-1 text-[13px] text-muted-foreground">
                  创建于 {{ selected.createdAt || '未知时间' }} · 密码使用 Argon2id 加盐哈希存储
                </div>
              </div>
            </div>

            <div class="flex flex-wrap items-center gap-2">
              <Button
                v-if="lockoutMap[selected.username.toLowerCase()]"
                variant="outline"
                size="sm"
                class="border-warning/40 text-warning"
                @click="unlockAccount(selected.username)"
              >
                <Unlock class="size-3.5" />立即解锁
              </Button>
              <Button variant="outline" size="sm" @click="openEdit(selected)"><Pencil class="size-3.5" />编辑</Button>
              <Button variant="outline" size="sm" @click="openPassword(selected)"><KeyRound class="size-3.5" />改密码</Button>
              <Button variant="ghost" size="sm" class="text-destructive hover:bg-destructive/10 hover:text-destructive" @click="confirmDelete = selected">
                <Trash2 class="size-3.5" />删除
              </Button>
            </div>
          </div>

          <div class="mt-5 grid grid-cols-1 gap-3 border-t border-border pt-5 sm:grid-cols-2">
            <div class="flex items-center justify-between rounded-xl border border-border bg-secondary/25 px-4 py-3">
              <div>
                <div class="text-[12px] font-medium text-muted-foreground">登录状态</div>
                <div class="mt-0.5 flex items-center gap-1.5 text-[13.5px] font-medium" :class="selected.enabled ? 'text-success' : 'text-muted-foreground'">
                  <component :is="selected.enabled ? CircleCheck : CircleSlash" class="size-4" />
                  {{ selected.enabled ? '允许登录与挂载' : '已禁用（认证直接拒绝）' }}
                </div>
              </div>
              <Switch aria-label="启用访问账号" :disabled="toggling" :model-value="selected.enabled" @change="(v) => toggleEnabled(selected, v)" />
            </div>

            <div class="rounded-xl border border-border bg-secondary/25 px-4 py-3">
              <div class="text-[12px] font-medium text-muted-foreground">权限范围</div>
              <div class="mt-0.5 flex items-center gap-1.5 text-[13.5px] font-medium">
                <component :is="selected.readOnly ? Eye : Pencil" class="size-4 text-primary" />
                {{ selected.readOnly ? '全局只读（禁止写入、删除、改名）' : '可读写（同时受目录权限与文件规则约束）' }}
              </div>
            </div>
          </div>
        </section>

        <!-- Mount Access Matrix -->
        <section class="surface-card overflow-hidden">
          <div class="flex items-center justify-between border-b border-border px-5 py-4">
            <div>
              <h3 class="text-[15px] font-semibold">可访问的共享目录</h3>
              <p class="text-[12.5px] text-muted-foreground">{{ mountSummary(selected) }}</p>
            </div>
            <Button variant="outline" size="sm" @click="openEdit(selected)">调整授权</Button>
          </div>

          <div v-if="mounts.length" class="divide-y divide-border/70">
            <RouterLink
              v-for="m in mounts"
              :key="m.id"
              :to="{ path: '/mounts', query: { id: m.id } }"
              class="flex items-center gap-3.5 px-5 py-3 transition-colors hover:bg-secondary/40"
            >
              <span
                class="flex size-8 shrink-0 items-center justify-center rounded-lg border"
                :class="(selected.mounts || []).includes('*') || (selected.mounts || []).includes(m.id)
                  ? 'border-primary/20 bg-accent text-primary'
                  : 'border-border bg-secondary text-muted-foreground'"
              >
                <FolderTree class="size-4" />
              </span>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="truncate text-[13.5px] font-medium">{{ m.name || m.urlPath }}</span>
                  <code class="mono text-[12px] text-primary">{{ m.urlPath }}</code>
                </div>
                <div class="mono truncate text-[12px] text-muted-foreground">{{ m.localPath }}</div>
              </div>
              <Badge v-if="!m.enabled" variant="neutral">目录已停用</Badge>
              <Badge
                v-else-if="(selected.mounts || []).includes('*') || (selected.mounts || []).includes(m.id)"
                variant="success"
              >
                <Check class="size-3" />已授权
              </Badge>
              <Badge v-else variant="neutral">未授权</Badge>
            </RouterLink>
          </div>
          <div v-else class="p-6 text-center text-[13px] text-muted-foreground">
            还没有共享目录，请先在「共享目录」中添加。
          </div>
        </section>

        <div class="flex items-start gap-2.5 rounded-2xl border border-border bg-secondary/30 px-4 py-3 text-[13px] text-muted-foreground">
          <ShieldCheck class="mt-0.5 size-4 shrink-0 text-primary" />
          <span>如需针对特定账号隐藏或限制某些文件后缀（如禁止访客下载源文件），可前往「文件规则」添加“指定账号”规则。</span>
        </div>
      </div>
    </div>

    <!-- Create / Edit Dialog -->
    <DialogRoot :open="dialogOpen" @update:open="(v) => { if (!v) dialogOpen = false }">
      <DialogOverlay />
      <DialogContent :title="editing ? '编辑账号' : '新建访问账号'" :description="editing ? '更新账号权限与可访问的共享目录' : '创建用于登录 WebDAV 的凭据'">
        <form class="flex flex-col gap-4" @submit.prevent="saveUser">
          <div class="flex flex-col gap-1.5">
            <Label for="user-name">用户名 <span class="text-destructive">*</span></Label>
            <Input id="user-name" v-model="form.username" maxlength="64" placeholder="例如 alice" autofocus />
            <div class="text-[12px] text-muted-foreground">不区分大小写，不能包含空格</div>
          </div>

          <div v-if="!editing" class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between">
              <Label for="user-pwd">初始密码 <span class="text-destructive">*</span></Label>
              <button type="button" class="inline-flex items-center gap-1 text-[12px] font-medium text-primary hover:underline" @click="fillGeneratedPwd('create')">
                <Wand2 class="size-3" />生成强密码
              </button>
            </div>
            <div class="relative">
              <Input id="user-pwd" v-model="form.password" :type="showPwd ? 'text' : 'password'" :class="cn(inputClass, 'pr-9')" placeholder="输入登录密码" autocomplete="new-password" />
              <button type="button" class="absolute right-2.5 top-1/2 -translate-y-1/2 text-muted-foreground hover:text-foreground" :aria-label="showPwd ? '隐藏密码' : '显示密码'" @click="showPwd = !showPwd">
                <component :is="showPwd ? EyeOff : Eye" class="size-4" />
              </button>
            </div>
            <div class="mt-1 flex flex-wrap gap-2">
              <span
                v-for="chk in passwordChecks(form.password)"
                :key="chk.label"
                class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11.5px]"
                :class="chk.ok ? 'bg-success/12 text-success' : 'bg-secondary text-muted-foreground'"
              >
                <Check v-if="chk.ok" class="size-3" />{{ chk.label }}
              </span>
            </div>
          </div>

          <div class="grid grid-cols-2 gap-3">
            <div class="flex flex-col gap-1.5">
              <Label>权限级别</Label>
              <div class="flex gap-2">
                <button
                  type="button"
                  :class="cn('flex h-9 flex-1 items-center justify-center gap-1.5 rounded-xl border text-[13px] transition-colors', !form.readOnly ? 'border-primary bg-accent text-accent-foreground font-medium' : 'border-input bg-card text-muted-foreground hover:bg-secondary')"
                  @click="form.readOnly = false"
                ><Pencil class="size-3.5" />读写</button>
                <button
                  type="button"
                  :class="cn('flex h-9 flex-1 items-center justify-center gap-1.5 rounded-xl border text-[13px] transition-colors', form.readOnly ? 'border-primary bg-accent text-accent-foreground font-medium' : 'border-input bg-card text-muted-foreground hover:bg-secondary')"
                  @click="form.readOnly = true"
                ><Eye class="size-3.5" />只读</button>
              </div>
            </div>
            <div class="flex flex-col gap-1.5">
              <Label>账号状态</Label>
              <div class="flex h-9 items-center gap-2 rounded-xl border border-input bg-card px-3">
                <Switch aria-label="启用新账号" v-model="form.enabled" />
                <span class="text-[13px]">{{ form.enabled ? '启用' : '禁用' }}</span>
              </div>
            </div>
          </div>

          <div class="flex flex-col gap-1.5">
            <Label>授权可访问的共享目录</Label>
            <div class="flex flex-col gap-2 rounded-xl border border-border bg-secondary/25 p-3">
              <label class="flex cursor-pointer items-center gap-2 text-[13px]">
                <Checkbox :model-value="form.mounts.includes('*')" @change="(v) => toggleFormMount('*', v)" />
                <span class="font-medium">全部目录</span>
                <span class="text-[12px] text-muted-foreground">（含后续新增）</span>
              </label>
              <div v-if="mounts.length" class="grid grid-cols-1 gap-1.5 border-t border-border/60 pt-2 sm:grid-cols-2">
                <label v-for="m in mounts" :key="m.id" class="flex cursor-pointer items-center gap-2 rounded-lg px-1.5 py-1 text-[13px] hover:bg-secondary/60">
                  <Checkbox :model-value="form.mounts.includes('*') || form.mounts.includes(m.id)" @change="(v) => toggleFormMount(m.id, v)" />
                  <span class="truncate">{{ m.name || m.urlPath }}</span>
                  <span class="mono ml-auto shrink-0 text-[11.5px] text-muted-foreground">{{ m.urlPath }}</span>
                </label>
              </div>
              <div v-if="mounts.length && !form.mounts.length" class="text-[12px] text-warning">未选择任何目录，此账号登录后将看不到共享文件夹</div>
            </div>
          </div>

          <div v-if="formError" role="alert" class="flex items-center gap-2 rounded-xl border border-destructive/25 bg-destructive/10 px-3 py-2 text-[13px] text-destructive">
            <CircleSlash class="size-3.5 shrink-0" />{{ formError }}
          </div>
        </form>
        <template #footer>
          <Button variant="outline" @click="dialogOpen = false">取消</Button>
          <Button :loading="saving" @click="saveUser"><Save class="size-3.5" />{{ editing ? '保存修改' : '创建账号' }}</Button>
        </template>
      </DialogContent>
    </DialogRoot>

    <!-- Password Dialog -->
    <DialogRoot :open="pwdOpen" @update:open="(v) => { if (!v) pwdOpen = false }">
      <DialogOverlay />
      <DialogContent title="修改登录密码" :description="`为账号 ${pwdTarget?.username || ''} 设置新密码`" width="440px">
        <form class="flex flex-col gap-4" @submit.prevent="savePassword">
          <div class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between">
              <Label for="new-password">新密码 <span class="text-destructive">*</span></Label>
              <button type="button" class="inline-flex items-center gap-1 text-[12px] font-medium text-primary hover:underline" @click="fillGeneratedPwd('reset')">
                <Wand2 class="size-3" />生成并复制强密码
              </button>
            </div>
            <Input id="new-password" v-model="newPwd.password" type="password" placeholder="输入新密码" autocomplete="new-password" />
            <div class="mt-1 flex flex-wrap gap-2">
              <span
                v-for="chk in passwordChecks(newPwd.password)"
                :key="chk.label"
                class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11.5px]"
                :class="chk.ok ? 'bg-success/12 text-success' : 'bg-secondary text-muted-foreground'"
              >
                <Check v-if="chk.ok" class="size-3" />{{ chk.label }}
              </span>
            </div>
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="confirm-password">确认新密码 <span class="text-destructive">*</span></Label>
            <Input id="confirm-password" v-model="newPwd.confirm" type="password" placeholder="再次输入新密码" autocomplete="new-password" />
          </div>
          <div v-if="pwdError" role="alert" class="flex items-center gap-2 rounded-xl border border-destructive/25 bg-destructive/10 px-3 py-2 text-[13px] text-destructive">
            <CircleSlash class="size-3.5 shrink-0" />{{ pwdError }}
          </div>
        </form>
        <template #footer>
          <Button variant="outline" @click="pwdOpen = false">取消</Button>
          <Button :loading="pwdSaving" @click="savePassword"><KeyRound class="size-3.5" />更新密码</Button>
        </template>
      </DialogContent>
    </DialogRoot>

    <ConfirmDialog
      :open="!!confirmDelete"
      :title="`删除账号「${confirmDelete?.username || ''}」？`"
      description="删除后该账号将立即无法登录，关联的“指定账号”文件规则也会一并清理。"
      confirm-text="删除账号"
      destructive
      :loading="deleting"
      @update:open="(v) => { if (!v) confirmDelete = null }"
      @confirm="doDelete"
    />
  </div>
</template>
