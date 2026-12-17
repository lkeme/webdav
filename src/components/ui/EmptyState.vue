<script setup>
import { cn } from '@/lib/utils';
const props = defineProps({
  icon: { type: [Object, Function], default: null },
  title: { type: String, default: '暂无内容' },
  description: { type: String, default: '' },
  class: { type: [String, Array, Object], default: '' },
});
</script>

<template>
  <div :class="cn('flex flex-col items-center justify-center px-6 py-12 text-center', props.class)">
    <div v-if="icon" class="mb-3 flex size-11 items-center justify-center rounded-xl border border-dashed border-border bg-secondary/50 text-muted-foreground">
      <component :is="icon" class="size-5" />
    </div>
    <div class="text-[15.5px] font-medium text-foreground">{{ title }}</div>
    <div v-if="description || $slots.description" class="mt-1 max-w-[320px] text-[14px] leading-5 text-muted-foreground">
      <slot name="description">{{ description }}</slot>
    </div>
    <div v-if="$slots.action" class="mt-4"><slot name="action" /></div>
  </div>
</template>
