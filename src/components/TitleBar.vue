<script setup>
import { ref, computed, onMounted, onBeforeUnmount } from 'vue';
import {
  Minus, Square, Copy, X, Search, Sun, Moon, Monitor, BookOpen, Menu, Play, Loader2,
} from '@lucide/vue';
import { toast } from 'vue-sonner';
import { api, isTauri, isPreviewMode } from '@/api';
import { appConfig, serverStatus, connectionError, theme, resolvedTheme, setTheme, appVersion } from '@/store';
import BrandLogo from './BrandLogo.vue';

const props = defineProps({
  title: { type: String, default: '' },
});
const emit = defineEmits(['open-search', 'open-guide', 'open-mobile-nav']);

const winPromise = isTauri
  ? import('@tauri-apps/api/window').then((m) => m.getCurrentWindow()).catch(() => null)
  : Promise.resolve(null);

const maximized = ref(false);
const togglingServer = ref(false);

const isRunning = computed(() => serverStatus.value.status === 'running');
const isBusy = computed(() => ['starting', 'stopping'].includes(serverStatus.value.status) || togglingServer.value);

const themeIcon = computed(() => (theme.value === 'system' ? Monitor : resolvedTheme.value === 'dark' ? Moon : Sun));
const themeLabel = computed(() => ({ light: '浅色模式', dark: '深色模式', system: '跟随系统' }[theme.value]));
function cycleTheme() {
  const modes = ['light', 'dark', 'system'];
  setTheme(modes[(modes.indexOf(theme.value) + 1) % 3]);
}

async function quickToggleServer() {
  if (isBusy.value || connectionError.value) return;
  togglingServer.value = true;
  try {
    const next = isRunning.value ? await api.stopServer() : await api.startServer(null);
    serverStatus.value = next;
    toast.success(next.status === 'running' ? '服务已启动' : '服务已停止');
  } catch (e) {
    toast.error('操作失败', { description: String(e?.message || e) });
  } finally {
    togglingServer.value = false;
  }
}

async function minimize() {
  try { (await winPromise)?.minimize(); } catch (_) {}
}
async function toggleMaximize() {
  try {
    const win = await winPromise;
    await win?.toggleMaximize();
    maximized.value = (await win?.isMaximized?.()) ?? false;
  } catch (_) {}
}
async function close() {
  try { (await winPromise)?.close(); } catch (_) {}
}

let unlistenResize = null;
onMounted(async () => {
  const win = await winPromise;
  if (!win) return;
  try {
    maximized.value = await win.isMaximized();
    unlistenResize = await win.onResized(async () => {
      try { maximized.value = await win.isMaximized(); } catch (_) {}
    });
  } catch (_) {}
});
onBeforeUnmount(() => { try { unlistenResize?.(); } catch (_) {} });
</script>

<template>
  <header
    class="relative z-30 flex h-[48px] shrink-0 select-none items-center justify-between gap-3 border-b border-border bg-sidebar/90 px-3 backdrop-blur-md"
    :data-tauri-drag-region="isTauri ? 'deep' : undefined"
  >
    <!-- Left: Mobile trigger + Brand + Current view -->
    <div class="flex min-w-0 items-center gap-2.5">
      <button
        class="inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground md:hidden"
        aria-label="打开导航"
        @click="emit('open-mobile-nav')"
      >
        <Menu class="size-4.5" />
      </button>

      <RouterLink to="/" class="flex items-center gap-2 rounded-lg px-1.5 py-1 transition-opacity hover:opacity-85">
        <BrandLogo :size="24" :active="isRunning" />
        <span class="text-[14px] font-semibold tracking-tight text-foreground">WebDAV</span>
        <span class="mono hidden rounded-md border border-border bg-card px-1.5 py-px text-[11px] font-medium text-muted-foreground sm:inline-block">
          v{{ appVersion }}
        </span>
        <span v-if="isPreviewMode" class="hidden rounded-md bg-accent px-1.5 py-px text-[11px] font-medium text-primary sm:inline-block">
          预览
        </span>
      </RouterLink>

      <span v-if="title" class="hidden items-center gap-2 text-[13px] text-muted-foreground sm:flex">
        <span class="text-border">/</span>
        <span class="font-medium text-foreground/85">{{ title }}</span>
      </span>
    </div>

    <!-- Center: Global Command Search trigger -->
    <button
      type="button"
      class="group hidden h-8 w-full max-w-[340px] items-center gap-2 rounded-xl border border-border bg-card/85 px-3 text-[12.5px] text-muted-foreground shadow-2xs transition-all hover:border-ring/40 hover:bg-card hover:text-foreground md:flex"
      aria-label="搜索工作区或执行快捷指令"
      @click="emit('open-search')"
    >
      <Search class="size-3.5 text-muted-foreground/70 transition-colors group-hover:text-primary" />
      <span class="truncate">搜索目录、账号、规则或指令…</span>
      <kbd class="ml-auto shrink-0">Ctrl K</kbd>
    </button>

    <!-- Right: Quick service pill + utility buttons + OS window controls -->
    <div class="flex shrink-0 items-center gap-1.5">
      <button
        type="button"
        class="inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground md:hidden"
        aria-label="搜索"
        @click="emit('open-search')"
      >
        <Search class="size-4" />
      </button>

      <!-- Live Service Pill -->
      <button
        v-if="appConfig"
        type="button"
        :disabled="isBusy || !!connectionError"
        :title="isRunning ? '点击停止 WebDAV 服务' : '点击立即启动 WebDAV 服务'"
        class="inline-flex h-7.5 items-center gap-2 rounded-full border px-2.5 text-[12.5px] font-medium transition-all"
        :class="
          connectionError
            ? 'border-destructive/25 bg-destructive/10 text-destructive'
            : isRunning
              ? 'border-success/30 bg-success/10 text-success hover:border-destructive/35 hover:bg-destructive/10 hover:text-destructive'
              : 'border-border bg-card text-muted-foreground hover:border-primary/35 hover:text-foreground'
        "
        @click="quickToggleServer"
      >
        <Loader2 v-if="isBusy" class="size-3 animate-spin" />
        <span
          v-else
          class="size-1.5 rounded-full"
          :class="connectionError ? 'bg-destructive' : isRunning ? 'bg-success animate-[pulse-soft_2.4s_ease-in-out_infinite]' : 'bg-muted-foreground/50'"
        ></span>
        <span class="tabular">
          {{ connectionError ? '连接中断' : isRunning ? `运行中 :${serverStatus.port}` : '已停止' }}
        </span>
        <template v-if="!isBusy && !connectionError">
          <svg v-if="isRunning" viewBox="0 0 16 16" class="size-3 opacity-85" fill="currentColor" aria-hidden="true">
            <rect x="3" y="3" width="10" height="10" rx="2.5" />
          </svg>
          <Play v-else class="size-3 fill-current opacity-85" />
        </template>
      </button>

      <span class="mx-0.5 hidden h-4 w-px bg-border sm:block"></span>

      <button
        type="button"
        class="inline-flex size-8 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
        :title="`外观：${themeLabel}（点击切换）`"
        :aria-label="`切换外观，当前${themeLabel}`"
        @click="cycleTheme"
      >
        <component :is="themeIcon" class="size-4" />
      </button>

      <button
        type="button"
        class="inline-flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[12.5px] font-medium text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
        title="客户端连接指南与扫码"
        @click="emit('open-guide')"
      >
        <BookOpen class="size-4" />
        <span class="hidden lg:inline">连接指南</span>
      </button>

      <!-- Native Window Controls (Tauri Windows) -->
      <div v-if="isTauri" class="ml-1 flex h-[48px] items-stretch border-l border-border/70 pl-1">
        <button
          class="flex w-10 items-center justify-center text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
          title="最小化"
          aria-label="最小化"
          @click="minimize"
        >
          <Minus class="size-3.5" />
        </button>
        <button
          class="flex w-10 items-center justify-center text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground"
          :title="maximized ? '还原' : '最大化'"
          :aria-label="maximized ? '还原' : '最大化'"
          @click="toggleMaximize"
        >
          <component :is="maximized ? Copy : Square" class="size-3" />
        </button>
        <button
          class="flex w-10 items-center justify-center text-muted-foreground transition-colors hover:bg-destructive hover:text-white"
          title="关闭"
          aria-label="关闭"
          @click="close"
        >
          <X class="size-4" />
        </button>
      </div>
    </div>
  </header>
</template>
