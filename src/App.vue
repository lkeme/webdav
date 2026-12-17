<script setup>
import { computed, onMounted, onBeforeUnmount, ref, watch } from 'vue';
import { useRoute } from 'vue-router';
import { Toaster, toast } from 'vue-sonner';
import {
  LayoutGrid, Users, FolderOpen, ShieldCheck, Activity, Settings2,
  PanelLeftClose, PanelLeftOpen, RefreshCw, Unplug, BookOpen, WifiOff, ArrowUpRight, X,
} from '@lucide/vue';
import {
  appConfig, serverStatus, startupWarning, loadingConfig, configError,
  connectionError, resolvedTheme, sidebarCollapsed, guideSeen, markGuideSeen,
  loadConfig, subscribeEvents, startStatusPolling, stopStatusPolling, setConfig,
} from './store';
import Button from './components/ui/Button.vue';
import TitleBar from './components/TitleBar.vue';
import CommandSearch from './components/CommandSearch.vue';
import ConnectionGuide from './components/ConnectionGuide.vue';

const route = useRoute();
const searchOpen = ref(false);
const guideOpen = ref(false);
const mobileNav = ref(false);
const online = ref(navigator.onLine);
let offEvents;
let disposed = false;

const primaryNav = [
  { name: 'overview', label: '共享工作台', icon: LayoutGrid, path: '/' },
  { name: 'mounts', label: '共享目录', icon: FolderOpen, path: '/mounts', countKey: 'mounts' },
  { name: 'users', label: '访问账号', icon: Users, path: '/users', countKey: 'users' },
  { name: 'rules', label: '文件规则', icon: ShieldCheck, path: '/rules', countKey: 'extRules' },
];

const systemNav = [
  { name: 'activity', label: '活动日志', icon: Activity, path: '/activity' },
  { name: 'settings', label: '偏好设置', icon: Settings2, path: '/settings' },
];

const pageTitle = computed(() => route.meta.title || '共享工作台');

function onKeydown(e) {
  if (e.key === 'Escape' && mobileNav.value) {
    mobileNav.value = false;
    return;
  }
  if (!(e.ctrlKey || e.metaKey)) return;
  if (e.key.toLowerCase() === 'k') {
    e.preventDefault();
    searchOpen.value = !searchOpen.value;
  }
  if (e.key.toLowerCase() === 'b') {
    e.preventDefault();
    sidebarCollapsed.value = !sidebarCollapsed.value;
  }
}

function updateOnline() { online.value = navigator.onLine; }

watch(() => route.fullPath, () => { mobileNav.value = false; });
watch(startupWarning, (v) => {
  if (v) toast.warning('首次启动安全提示', { description: v, duration: 10000 });
});

onMounted(async () => {
  window.addEventListener('keydown', onKeydown);
  window.addEventListener('online', updateOnline);
  window.addEventListener('offline', updateOnline);
  await loadConfig();
  if (disposed) return;
  if (appConfig.value) {
    try {
      offEvents = await subscribeEvents();
      if (disposed) offEvents?.();
    } catch (_) {}
  }
  if (!disposed) startStatusPolling();
});

onBeforeUnmount(() => {
  disposed = true;
  window.removeEventListener('keydown', onKeydown);
  window.removeEventListener('online', updateOnline);
  window.removeEventListener('offline', updateOnline);
  stopStatusPolling();
  offEvents?.();
});
</script>

<template>
  <div class="flex h-full flex-col overflow-hidden bg-background text-foreground">
    <a class="skip-link" href="#main-content">跳到主要内容</a>

    <TitleBar
      :title="pageTitle"
      @open-search="searchOpen = true"
      @open-guide="guideOpen = true; markGuideSeen()"
      @open-mobile-nav="mobileNav = true"
    />

    <div class="relative flex min-h-0 flex-1">
      <!-- Mobile scrim -->
      <Transition
        enter-active-class="transition-opacity duration-200"
        enter-from-class="opacity-0"
        enter-to-class="opacity-100"
        leave-active-class="transition-opacity duration-150"
        leave-from-class="opacity-100"
        leave-to-class="opacity-0"
      >
        <button
          v-if="mobileNav"
          class="fixed inset-0 z-40 bg-black/45 backdrop-blur-[2px] md:hidden"
          aria-label="关闭导航"
          @click="mobileNav = false"
        ></button>
      </Transition>

      <!-- Sidebar Rail -->
      <aside
        :class="[
          'z-45 flex shrink-0 flex-col border-r border-sidebar-border bg-sidebar transition-[width,transform] duration-200 ease-out',
          'fixed inset-y-0 left-0 md:static',
          mobileNav ? 'translate-x-0 w-[236px]' : '-translate-x-full md:translate-x-0',
          sidebarCollapsed ? 'md:w-[68px]' : 'md:w-[224px]',
        ]"
        aria-label="主导航"
      >
        <div class="flex flex-1 flex-col gap-5 overflow-y-auto px-3 py-4">
          <!-- Workspace group -->
          <div>
            <div v-show="!sidebarCollapsed || mobileNav" class="mb-2 px-2.5 text-[11px] font-semibold tracking-wider text-muted-foreground/75 uppercase">
              工作空间
            </div>
            <nav class="flex flex-col gap-1">
              <RouterLink
                v-for="item in primaryNav"
                :key="item.name"
                :to="item.path"
                :title="sidebarCollapsed ? item.label : undefined"
                :aria-current="route.name === item.name ? 'page' : undefined"
                :class="[
                  'group relative flex h-10 items-center gap-3 rounded-xl px-3 text-[13.5px] font-medium transition-all duration-150',
                  sidebarCollapsed && !mobileNav ? 'justify-center px-0' : '',
                  route.name === item.name
                    ? 'bg-sidebar-accent text-sidebar-accent-foreground shadow-2xs'
                    : 'text-sidebar-muted hover:bg-sidebar-hover hover:text-sidebar-foreground',
                ]"
              >
                <span
                  v-if="route.name === item.name"
                  class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-primary"
                ></span>
                <component
                  :is="item.icon"
                  class="size-[18px] shrink-0 transition-transform duration-150 group-hover:scale-105"
                  :stroke-width="route.name === item.name ? 2 : 1.75"
                />
                <span v-show="!sidebarCollapsed || mobileNav" class="truncate">{{ item.label }}</span>
                <span
                  v-if="item.countKey && appConfig && (!sidebarCollapsed || mobileNav)"
                  class="ml-auto rounded-md px-1.5 py-0.5 text-[11.5px] tabular"
                  :class="route.name === item.name ? 'bg-primary/12 text-primary font-semibold' : 'text-muted-foreground/80'"
                >
                  {{ appConfig[item.countKey]?.length || 0 }}
                </span>
              </RouterLink>
            </nav>
          </div>

          <!-- System group -->
          <div>
            <div v-show="!sidebarCollapsed || mobileNav" class="mb-2 px-2.5 text-[11px] font-semibold tracking-wider text-muted-foreground/75 uppercase">
              观测与系统
            </div>
            <nav class="flex flex-col gap-1">
              <RouterLink
                v-for="item in systemNav"
                :key="item.name"
                :to="item.path"
                :title="sidebarCollapsed ? item.label : undefined"
                :aria-current="route.name === item.name ? 'page' : undefined"
                :class="[
                  'group relative flex h-10 items-center gap-3 rounded-xl px-3 text-[13.5px] font-medium transition-all duration-150',
                  sidebarCollapsed && !mobileNav ? 'justify-center px-0' : '',
                  route.name === item.name
                    ? 'bg-sidebar-accent text-sidebar-accent-foreground shadow-2xs'
                    : 'text-sidebar-muted hover:bg-sidebar-hover hover:text-sidebar-foreground',
                ]"
              >
                <span
                  v-if="route.name === item.name"
                  class="absolute left-0 top-2 bottom-2 w-[3px] rounded-r-full bg-primary"
                ></span>
                <component
                  :is="item.icon"
                  class="size-[18px] shrink-0 transition-transform duration-150 group-hover:scale-105"
                  :stroke-width="route.name === item.name ? 2 : 1.75"
                />
                <span v-show="!sidebarCollapsed || mobileNav" class="truncate">{{ item.label }}</span>
              </RouterLink>
            </nav>
          </div>
        </div>

        <!-- Bottom Quick Guide (first-run only) + Version + Collapse -->
        <div class="border-t border-sidebar-border p-3 space-y-2">
          <div
            v-if="!guideSeen && (!sidebarCollapsed || mobileNav)"
            class="group relative rounded-xl border border-border bg-card/85 p-3 transition-all hover:border-primary/35 hover:bg-card"
          >
            <button
              type="button"
              class="flex w-full items-start gap-2.5 text-left"
              @click="guideOpen = true; markGuideSeen()"
            >
              <span class="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-lg bg-accent text-primary">
                <BookOpen class="size-3.5" />
              </span>
              <span class="min-w-0 flex-1 pr-4">
                <span class="flex items-center gap-1 text-[12.5px] font-semibold text-foreground">
                  首次连接向导
                  <ArrowUpRight class="size-3.5 text-muted-foreground" />
                </span>
                <span class="mt-0.5 block text-[11.5px] text-muted-foreground">电脑挂载与手机扫码</span>
              </span>
            </button>
            <button
              type="button"
              class="absolute right-2 top-2 rounded-md p-1 text-muted-foreground/70 opacity-70 transition-opacity hover:bg-secondary hover:text-foreground group-hover:opacity-100"
              title="不再显示此提示（可在顶栏随时打开）"
              aria-label="隐藏侧栏连接向导"
              @click.stop="markGuideSeen()"
            >
              <X class="size-3" />
            </button>
          </div>

          <button
            type="button"
            class="hidden h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-[12.5px] text-muted-foreground transition-colors hover:bg-sidebar-hover hover:text-foreground md:flex"
            :class="sidebarCollapsed ? 'justify-center px-0' : ''"
            :aria-label="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
            title="切换侧栏 (Ctrl+B)"
            @click="sidebarCollapsed = !sidebarCollapsed"
          >
            <component :is="sidebarCollapsed ? PanelLeftOpen : PanelLeftClose" class="size-4" />
            <span v-show="!sidebarCollapsed">收起侧栏</span>
            <kbd v-show="!sidebarCollapsed" class="ml-auto">Ctrl B</kbd>
          </button>
        </div>
      </aside>

      <!-- Main Content Canvas -->
      <div class="ambient-backdrop flex min-w-0 flex-1 flex-col">
        <div
          v-if="!online && !configError"
          class="flex items-center gap-2 border-b border-border bg-secondary/70 px-5 py-2 text-[12.5px] text-muted-foreground"
          role="status"
        >
          <WifiOff class="size-3.5 shrink-0" />
          <span>当前网络处于离线状态，本机共享与配置管理不受影响，局域网设备连接可能暂不可达。</span>
        </div>

        <div
          v-if="connectionError && appConfig"
          class="flex items-center gap-2 border-b border-destructive/20 bg-destructive/10 px-5 py-2 text-[12.5px] text-destructive"
          role="alert"
        >
          <Unplug class="size-3.5 shrink-0" />
          <span class="flex-1 truncate">与本地后台服务的连接暂时中断，当前展示为缓存快照。</span>
          <Button size="sm" variant="ghost" @click="loadConfig">重新连接</Button>
        </div>

        <main id="main-content" class="relative min-h-0 flex-1 overflow-hidden outline-none" tabindex="-1">
          <!-- Fatal connection error -->
          <div v-if="configError" class="flex h-full flex-col items-center justify-center px-6 text-center">
            <div class="mb-4 flex size-16 items-center justify-center rounded-2xl border border-border bg-card shadow-sm">
              <Unplug class="size-7 text-muted-foreground" />
            </div>
            <span class="mono text-[11px] font-semibold tracking-widest text-primary uppercase">Workspace Disconnected</span>
            <h1 class="mt-2 text-[22px] font-semibold tracking-tight">暂时无法连接本地工作区</h1>
            <p class="mt-2 max-w-[440px] text-[13.5px] leading-relaxed text-muted-foreground">
              WebDAV Studio 需要与本地后台服务通信才能读取挂载点、账号与实时日志。
            </p>
            <div class="mt-4 max-w-[460px] rounded-xl border border-border bg-card px-4 py-2.5 text-[12.5px] text-muted-foreground">
              {{ configError }}
            </div>
            <Button class="mt-6" :loading="loadingConfig" @click="loadConfig">
              <RefreshCw class="size-4" />重新连接
            </Button>
          </div>

          <!-- Initial Skeleton -->
          <div v-else-if="loadingConfig && !appConfig" class="mx-auto max-w-[1320px] p-8" role="status" aria-label="正在加载工作区">
            <div class="shimmer h-8 w-56"></div>
            <div class="shimmer mt-6 h-52 w-full rounded-2xl"></div>
            <div class="mt-6 grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-4">
              <div v-for="n in 4" :key="n" class="shimmer h-28 rounded-2xl"></div>
            </div>
          </div>

          <!-- Active Route View -->
          <RouterView v-else-if="appConfig" v-slot="{ Component }">
            <Transition name="page-fade" mode="out-in">
              <component
                :is="Component"
                :key="route.name"
                @config-changed="setConfig"
                @connect="guideOpen = true; markGuideSeen()"
              />
            </Transition>
          </RouterView>
        </main>
      </div>
    </div>

    <CommandSearch v-model:open="searchOpen" @open-guide="guideOpen = true" />
    <ConnectionGuide v-model:open="guideOpen" />
    <Toaster position="bottom-right" :theme="resolvedTheme" :rich-colors="true" :duration="3200" :offset="20" />
  </div>
</template>
