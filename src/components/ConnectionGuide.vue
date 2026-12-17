<script setup>
import { computed, ref } from 'vue';
import { useRouter } from 'vue-router';
import { Copy, Check, ArrowUpRight, Monitor, Apple, Smartphone, Terminal, FolderOpen, KeyRound, QrCode as QrIcon } from '@lucide/vue';
import { toast } from 'vue-sonner';
import { serverStatus, appConfig } from '@/store';
import Button from './ui/Button.vue';
import Badge from './ui/Badge.vue';
import QrCode from './QrCode.vue';
import DialogRoot from './ui/DialogRoot.vue';
import DialogOverlay from './ui/DialogOverlay.vue';
import DialogContent from './ui/DialogContent.vue';

defineProps({ open: Boolean });
const emit = defineEmits(['update:open']);
const router = useRouter();

const activeOs = ref('windows');
const copied = ref('');

const urls = computed(() => (serverStatus.value.status === 'running' ? serverStatus.value.urls || [] : []));
const lanUrls = computed(() =>
  urls.value.filter((u) => {
    try {
      const h = new URL(u).hostname;
      return !['127.0.0.1', 'localhost', '[::1]'].includes(h);
    } catch (_) {
      return false;
    }
  })
);
const primaryUrl = computed(() => lanUrls.value[0] || urls.value[0] || `http://127.0.0.1:${appConfig.value?.server?.port || 9876}`);
const firstMountPath = computed(() => appConfig.value?.mounts?.find((m) => m.enabled)?.urlPath || '/diskC');
const firstUser = computed(() => appConfig.value?.users?.find((u) => u.enabled)?.username || 'admin');

function go(path) {
  emit('update:open', false);
  router.push(path);
}

async function copy(text, label = '已复制到剪贴板') {
  try {
    await navigator.clipboard.writeText(text);
    copied.value = text;
    toast.success(label);
    setTimeout(() => { if (copied.value === text) copied.value = ''; }, 1800);
  } catch (_) {
    toast.error('复制失败，请选中后手动复制');
  }
}

const osTabs = [
  { id: 'windows', label: 'Windows', icon: Monitor },
  { id: 'macos', label: 'macOS', icon: Apple },
  { id: 'mobile', label: '手机 / 平板', icon: Smartphone },
  { id: 'cli', label: '命令行 / 测试', icon: Terminal },
];
</script>

<template>
  <DialogRoot :open="open" @update:open="emit('update:open', $event)">
    <DialogOverlay />
    <DialogContent title="连接设备指南" description="将本机的 WebDAV 共享目录挂载到电脑、手机或第三方同步工具" width="660px">
      <div class="flex flex-col gap-5">
        <!-- Connection Status Banner -->
        <div
          v-if="!urls.length"
          class="flex items-center justify-between gap-3 rounded-xl border border-warning/30 bg-warning/10 px-4 py-3 text-[13px] text-warning"
        >
          <span>WebDAV 服务尚未启动，启动后此处会生成可用的局域网地址与二维码。</span>
        </div>

        <!-- OS Tabs -->
        <div class="inline-flex flex-wrap gap-1 rounded-xl bg-secondary/80 p-1">
          <button
            v-for="tab in osTabs"
            :key="tab.id"
            type="button"
            class="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg px-3 py-1.5 text-[13px] font-medium transition-all"
            :class="activeOs === tab.id ? 'bg-card text-foreground shadow-xs' : 'text-muted-foreground hover:text-foreground'"
            @click="activeOs = tab.id"
          >
            <component :is="tab.icon" class="size-3.5" />
            <span>{{ tab.label }}</span>
          </button>
        </div>

        <!-- Windows -->
        <div v-if="activeOs === 'windows'" class="space-y-4">
          <div class="rounded-xl border border-border bg-secondary/30 p-4 text-[13.5px] leading-relaxed">
            <div class="font-semibold text-foreground">方法 1：资源管理器“映射网络驱动器”</div>
            <ol class="mt-2 list-decimal space-y-1.5 pl-4 text-muted-foreground">
              <li>打开「此电脑」，顶部菜单选择 <strong class="text-foreground">映射网络驱动器</strong>（或右键「添加一个网络位置」）。</li>
              <li>在文件夹地址中粘贴下方挂载地址，并勾选“使用其他凭据连接”。</li>
              <li>输入你在「访问账号」中配置的用户名与密码即可像本地硬盘一样读写。</li>
            </ol>
          </div>
          <div class="rounded-xl border border-border bg-card p-4">
            <div class="flex items-center justify-between text-[12.5px] font-medium text-muted-foreground">
              <span>方法 2：命令行一键挂载（映射为 Z: 盘）</span>
              <button class="inline-flex items-center gap-1 text-primary hover:underline" @click="copy(`net use Z: ${primaryUrl}${firstMountPath} /user:${firstUser} *`, '命令已复制')">
                <component :is="copied.startsWith('net use') ? Check : Copy" class="size-3.5" />复制命令
              </button>
            </div>
            <code class="mono mt-2 block overflow-x-auto rounded-lg bg-secondary/60 px-3 py-2 text-[12.5px] text-foreground selectable">
              net use Z: {{ primaryUrl }}{{ firstMountPath }} /user:{{ firstUser }} *
            </code>
            <p class="mt-2 text-[12px] text-muted-foreground">注：Windows 默认限制 HTTP 基本认证跨局域网连接，建议开启 HTTPS，或使用 RaiDrive / Cyberduck 客户端。</p>
          </div>
        </div>

        <!-- macOS -->
        <div v-else-if="activeOs === 'macos'" class="space-y-3">
          <div class="rounded-xl border border-border bg-secondary/30 p-4 text-[13.5px] leading-relaxed">
            <div class="font-semibold text-foreground">在访达 (Finder) 中挂载</div>
            <ol class="mt-2 list-decimal space-y-1.5 pl-4 text-muted-foreground">
              <li>打开访达，按下快捷键 <kbd>⌘ K</kbd>（或菜单栏「前往 → 连接服务器」）。</li>
              <li>粘贴下方的局域网地址（可附带具体目录路径如 <code class="mono text-foreground">{{ firstMountPath }}</code>）。</li>
              <li>选择「注册用户」，输入账号密码即可自动挂载到桌面。</li>
            </ol>
          </div>
        </div>

        <!-- Mobile QR -->
        <div v-else-if="activeOs === 'mobile'" class="space-y-4">
          <div v-if="lanUrls.length" class="grid grid-cols-1 gap-4 sm:grid-cols-[auto_1fr]">
            <div class="flex flex-col items-center justify-center rounded-2xl border border-border bg-secondary/25 p-4">
              <QrCode :value="lanUrls[0]" :size="132" />
              <span class="mt-2 flex items-center gap-1 text-[11.5px] text-muted-foreground">
                <QrIcon class="size-3" />局域网快捷扫码
              </span>
            </div>
            <div class="flex flex-col justify-center space-y-2.5 text-[13.5px]">
              <div class="font-semibold text-foreground">在手机 / 平板上直接连接</div>
              <p class="text-muted-foreground">
                支持 <strong class="text-foreground">iOS 文件 / Documents / Infuse</strong>、Android <strong class="text-foreground">Solid Explorer / ES 文件浏览器</strong>。
              </p>
              <div class="rounded-xl border border-border bg-card px-3 py-2">
                <div class="text-[11.5px] text-muted-foreground">服务器地址（同一 Wi-Fi 下可用）</div>
                <div class="mt-1 flex items-center justify-between gap-2">
                  <code class="mono truncate text-[13px] text-primary selectable">{{ lanUrls[0] }}</code>
                  <button class="text-muted-foreground hover:text-primary" @click="copy(lanUrls[0])">
                    <component :is="copied === lanUrls[0] ? Check : Copy" class="size-3.5" />
                  </button>
                </div>
              </div>
            </div>
          </div>
          <div v-else class="rounded-xl border border-border bg-secondary/30 p-4 text-[13px] text-muted-foreground">
            请先在「偏好设置」中将监听地址设为 <code class="mono text-foreground">0.0.0.0</code> 并启动服务，即可生成局域网二维码。
          </div>
        </div>

        <!-- CLI -->
        <div v-else class="space-y-3">
          <div class="rounded-xl border border-border bg-card p-4">
            <div class="flex items-center justify-between text-[12.5px] font-medium text-muted-foreground">
              <span>使用 curl 测试 WebDAV PROPFIND 列表</span>
              <button class="inline-flex items-center gap-1 text-primary hover:underline" @click="copy(`curl -i -X PROPFIND -H &quot;Depth: 1&quot; -u ${firstUser} ${primaryUrl}${firstMountPath}/`, '测试命令已复制')">
                <Copy class="size-3.5" />复制
              </button>
            </div>
            <code class="mono mt-2 block overflow-x-auto rounded-lg bg-secondary/60 px-3 py-2 text-[12.5px] text-foreground selectable">
              curl -i -X PROPFIND -H "Depth: 1" -u {{ firstUser }} {{ primaryUrl }}{{ firstMountPath }}/
            </code>
          </div>
        </div>

        <!-- All Active URLs -->
        <div v-if="urls.length" class="space-y-2 border-t border-border pt-4">
          <div class="text-[12px] font-medium text-muted-foreground">当前可用连接地址</div>
          <div class="space-y-1.5">
            <div
              v-for="u in urls"
              :key="u"
              class="flex items-center justify-between gap-3 rounded-xl border border-border bg-secondary/25 px-3 py-2"
            >
              <div class="flex min-w-0 items-center gap-2">
                <Badge :variant="u.includes('127.0.0.1') ? 'neutral' : 'primary'">
                  {{ u.includes('127.0.0.1') ? '本机' : '局域网' }}
                </Badge>
                <code class="mono truncate text-[13px] selectable">{{ u }}</code>
              </div>
              <button class="inline-flex size-7 items-center justify-center rounded-lg text-muted-foreground transition-colors hover:bg-card hover:text-primary" @click="copy(u)">
                <component :is="copied === u ? Check : Copy" class="size-3.5" />
              </button>
            </div>
          </div>
        </div>

        <!-- Quick navigation links -->
        <div class="flex flex-wrap gap-2 border-t border-border pt-3 text-[12.5px]">
          <button class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-card px-3 py-1.5 text-muted-foreground transition-colors hover:text-primary" @click="go('/mounts')">
            <FolderOpen class="size-3.5" />管理共享目录<ArrowUpRight class="size-3" />
          </button>
          <button class="inline-flex items-center gap-1.5 rounded-lg border border-border bg-card px-3 py-1.5 text-muted-foreground transition-colors hover:text-primary" @click="go('/users')">
            <KeyRound class="size-3.5" />管理访问账号<ArrowUpRight class="size-3" />
          </button>
        </div>
      </div>

      <template #footer>
        <Button @click="emit('update:open', false)">完成</Button>
      </template>
    </DialogContent>
  </DialogRoot>
</template>
