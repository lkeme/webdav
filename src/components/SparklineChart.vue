<script setup>
import { computed, ref } from 'vue';

const props = defineProps({
  points: { type: Array, default: () => [] },
  height: { type: Number, default: 44 },
});

const hoverIndex = ref(null);

const normalized = computed(() => {
  const list = props.points?.length ? props.points : Array.from({ length: 24 }, () => ({ reads: 0, writes: 0, errors: 0 }));
  const totals = list.map((p) => (p.reads || 0) + (p.writes || 0) + (p.errors || 0));
  const max = Math.max(4, ...totals);
  const w = 180;
  const h = props.height;
  const padY = 4;
  const step = w / Math.max(1, list.length - 1);

  const coords = totals.map((v, i) => ({
    x: Number((i * step).toFixed(2)),
    y: Number((h - padY - ((v / max) * (h - padY * 2))).toFixed(2)),
    total: v,
    reads: list[i]?.reads || 0,
    writes: list[i]?.writes || 0,
    errors: list[i]?.errors || 0,
    label: list[i]?.label || '',
  }));

  const line = coords.map((c, i) => `${i === 0 ? 'M' : 'L'} ${c.x} ${c.y}`).join(' ');
  const area = `${line} L ${w} ${h} L 0 ${h} Z`;
  return { line, area, coords, w, h };
});

const activePoint = computed(() =>
  hoverIndex.value !== null ? normalized.value.coords[hoverIndex.value] || null : null
);

function onMove(e) {
  const rect = e.currentTarget.getBoundingClientRect();
  if (!rect.width) return;
  const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
  hoverIndex.value = Math.round(ratio * (normalized.value.coords.length - 1));
}
</script>

<template>
  <div class="relative select-none" @mousemove="onMove" @mouseleave="hoverIndex = null">
    <svg
      :viewBox="`0 0 ${normalized.w} ${normalized.h}`"
      class="h-[44px] w-full overflow-visible"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="spark-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color="var(--primary)" stop-opacity="0.24" />
          <stop offset="100%" stop-color="var(--primary)" stop-opacity="0.0" />
        </linearGradient>
      </defs>
      <path :d="normalized.area" fill="url(#spark-fill)" />
      <path
        :d="normalized.line"
        fill="none"
        stroke="var(--primary)"
        stroke-width="1.75"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <line
        v-if="activePoint"
        :x1="activePoint.x"
        y1="0"
        :x2="activePoint.x"
        :y2="normalized.h"
        stroke="var(--border)"
        stroke-dasharray="2 2"
      />
      <circle
        v-if="activePoint || normalized.coords.length"
        :cx="(activePoint || normalized.coords[normalized.coords.length - 1]).x"
        :cy="(activePoint || normalized.coords[normalized.coords.length - 1]).y"
        r="2.8"
        fill="var(--primary)"
      />
    </svg>
    <div
      v-if="activePoint"
      class="pointer-events-none absolute -top-7 right-0 whitespace-nowrap rounded-md border border-border bg-popover px-1.5 py-0.5 text-[10.5px] tabular text-popover-foreground shadow-sm"
    >
      {{ activePoint.label || '当前' }} · {{ activePoint.total }} 次
    </div>
  </div>
</template>
