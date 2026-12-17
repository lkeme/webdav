<script setup>
import { computed, ref, watch, nextTick } from 'vue';
import { useRouter } from 'vue-router';
import { toast } from 'vue-sonner';
import {
  Search, FolderOpen, Users, ShieldCheck, ArrowUpRight, LayoutGrid,
  Activity, Settings2, Play, Square, RotateCw, SunMoon, BookOpen, Plus,
} from '@lucide/vue';
import { api } from '@/api';
import { appConfig, serverStatus, theme, setTheme } from '@/store';
import DialogRoot from './ui/DialogRoot.vue';
import DialogOverlay from './ui/DialogOverlay.vue';
import DialogContent from './ui/DialogContent.vue';

const props = defineProps({ open: Boolean });
const emit = defineEmits(['update:open', 'open-guide']);
const router = useRouter();
const query = ref('');
const active = ref(0);
const input = ref(null);

const isRunning = computed(() => serverStatus.value.status === 'running');

const pages = [
  { label: '共享工作台', detail: '服务总览、实时吞吐与连接地址', path: '/', icon: LayoutGrid, type: '页面' },
  { label: '共享目录', detail: '管理本地磁盘映射与权限策略', path: '/mounts', icon: FolderOpen, type: '页面' },
  { label: '访问账号', detail: '创建账号、修改密码与白名单授权', path: '/users', icon: Users, type: '页面' },
  { label: '文件规则', detail: '后缀隐藏、禁止读取与禁止写入规则', path: '/rules', icon: ShieldCheck, type: '页面' },
  { label: '活动日志', detail: '查看实时请求流与导出诊断包', path: '/activity', icon: Activity, type: '页面' },
  { label: '偏好设置', detail: '监听地址、HTTPS 证书与安全策略', path: '/settings', icon: Settings2, type: '页面' },
];

const quickActions = computed(() => [
  {
    id: 'act-toggle-server',
    label: isRunning.value ? '停止 WebDAV 服务' : '启动 WebDAV 服务',
    detail: isRunning.value ? `当前正在端口 :${serverStatus.value.port} 运行` : '立即开始监听并接受客户端连接',
    icon: isRunning.value ? Square : Play,
    type: '快捷操作',
    run: async () => {
      const next = isRunning.value ? await api.stopServer() : await api.startServer(null);
      serverStatus.value = next;
      toast.success(next.status === 'running' ? '服务已启动' : '服务已停止');
    },
  },
  ...(isRunning.value
    ? [{
        id: 'act-restart',
        label: '重启 WebDAV 服务',
        detail: '平滑重新加载端口与 TLS 配置',
        icon: RotateCw,
        type: '快捷操作',
        run: async () => {
          serverStatus.value = await api.restartServer();
          toast.success('服务已重启');
        },
      }]
    : []),
  {
    id: 'act-guide',
    label: '打开设备连接指南 / 二维码',
    detail: '查看 Windows、macOS、手机扫码连接方法',
    icon: BookOpen,
    type: '快捷操作',
    run: () => emit('open-guide'),
  },
  {
    id: 'act-add-mount',
    label: '添加新的共享目录',
    detail: '选择本地文件夹并配置 WebDAV 路径',
    icon: Plus,
    type: '快捷操作',
    run: () => router.push('/mounts?create=1'),
  },
  {
    id: 'act-theme',
    label: '切换外观主题（浅色 / 深色 / 系统）',
    detail: `当前模式：${{ light: '浅色', dark: '深色', system: '跟随系统' }[theme.value]}`,
    icon: SunMoon,
    type: '快捷操作',
    run: () => {
      const modes = ['light', 'dark', 'system'];
      const next = modes[(modes.indexOf(theme.value) + 1) % 3];
      setTheme(next);
      toast.success(`已切换为${{ light: '浅色模式', dark: '深色模式', system: '跟随系统' }[next]}`);
    },
  },
]);

const results = computed(() => {
  const q = query.value.trim().toLowerCase();
  const objects = [
    ...(appConfig.value?.mounts || []).map((m) => ({
      label: m.name || m.urlPath,
      detail: `${m.urlPath} · ${m.localPath}`,
      path: '/mounts',
      id: m.id,
      icon: FolderOpen,
      type: '共享目录',
    })),
    ...(appConfig.value?.users || []).map((u) => ({
      label: u.username,
      detail: `${u.enabled ? '已启用' : '已禁用'} · ${u.readOnly ? '只读' : '读写'}`,
      path: '/users',
      id: u.id,
      icon: Users,
      type: '访问账号',
    })),
    ...(appConfig.value?.extRules || []).map((r) => ({
      label: r.pattern,
      detail: r.note || '文件过滤规则',
      path: '/rules',
      id: r.id,
      icon: ShieldCheck,
      type: '文件规则',
    })),
  ];
  const all = [...quickActions.value, ...objects, ...pages];
  if (!q) return [...quickActions.value.slice(0, 3), ...pages];
  return all.filter((r) => `${r.label} ${r.detail} ${r.type}`.toLowerCase().includes(q)).slice(0, 24);
});

watch(query, () => { active.value = 0; });
watch(() => props.open, async (v) => {
  if (v) {
    query.value = '';
    active.value = 0;
    await nextTick();
    input.value?.focus();
  }
});

async function choose(r) {
  if (!r) return;
  emit('update:open', false);
  if (r.run) {
    try { await r.run(); } catch (e) { toast.error('执行失败', { description: String(e?.message || e) }); }
    return;
  }
  router.push({ path: r.path, query: r.id ? { id: r.id } : {} });
}

function onKey(e) {
  if (['ArrowDown', 'ArrowUp'].includes(e.key)) {
    e.preventDefault();
    const len = results.value.length;
    if (!len) return;
    active.value = (active.value + (e.key === 'ArrowDown' ? 1 : -1) + len) % len;
    document.getElementById(`workspace-result-${active.value}`)?.scrollIntoView({ block: 'nearest' });
  }
  if (e.key === 'Enter') {
    e.preventDefault();
    choose(results.value[active.value]);
  }
}
</script>

<template>
  <DialogRoot :open="open" @update:open="emit('update:open', $event)">
    <DialogOverlay />
    <DialogContent title="指令与搜索" description="快速跳转页面、查找共享资源或一键控制服务" width="600px">
      <div class="flex items-center gap-2.5 border-b border-border pb-3">
        <Search class="size-4.5 text-muted-foreground" />
        <input
          ref="input"
          v-model="query"
          role="combobox"
          aria-label="搜索工作区"
          aria-autocomplete="list"
          aria-controls="workspace-results"
          :aria-expanded="true"
          :aria-activedescendant="results.length ? `workspace-result-${active}` : undefined"
          class="min-w-0 flex-1 bg-transparent text-[14.5px] text-foreground outline-none placeholder:text-muted-foreground/70"
          placeholder="输入目录名、账号、模式或“启动”“切换主题”…"
          @keydown="onKey"
        />
      </div>

      <div class="mt-3 mb-1.5 text-[11.5px] font-medium text-muted-foreground">
        {{ query ? `${results.length} 个匹配结果` : '快捷操作与导航' }}
      </div>

      <div id="workspace-results" class="scroll-area max-h-[min(46vh,360px)] space-y-1" role="listbox" aria-label="搜索结果">
        <button
          v-for="(r, i) in results"
          :id="`workspace-result-${i}`"
          :key="(r.id || r.path) + r.label"
          role="option"
          :aria-selected="i === active"
          class="flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-colors"
          :class="i === active ? 'bg-accent text-accent-foreground' : 'hover:bg-secondary/70'"
          @mouseenter="active = i"
          @click="choose(r)"
        >
          <span
            class="flex size-8 shrink-0 items-center justify-center rounded-lg border"
            :class="i === active ? 'border-primary/25 bg-card text-primary' : 'border-border bg-secondary/60 text-muted-foreground'"
          >
            <component :is="r.icon" class="size-4" />
          </span>
          <span class="min-w-0 flex-1">
            <strong class="block truncate text-[13.5px] font-medium text-foreground">{{ r.label }}</strong>
            <small class="block truncate text-[12px] text-muted-foreground">{{ r.detail }}</small>
          </span>
          <span class="shrink-0 rounded-md border border-border bg-card px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
            {{ r.type }}
          </span>
          <ArrowUpRight class="size-3.5 shrink-0 text-muted-foreground/70" />
        </button>

        <div v-if="!results.length" class="py-10 text-center text-[13.5px] text-muted-foreground">
          没有找到与「{{ query }}」相关的内容
        </div>
      </div>

      <template #footer>
        <div class="flex w-full items-center justify-between text-[12px] text-muted-foreground">
          <div class="flex items-center gap-2">
            <span><kbd>↑</kbd> <kbd>↓</kbd> 选择</span>
            <span><kbd>Enter</kbd> 执行</span>
            <span><kbd>Esc</kbd> 关闭</span>
          </div>
          <span><kbd>Ctrl K</kbd> 随时唤起</span>
        </div>
      </template>
    </DialogContent>
  </DialogRoot>
</template>
