<script setup>
import { cn } from '@/lib/utils';
const props = defineProps({ class: { type: [String, Array, Object], default: '' } });
</script>

<template>
  <label :class="cn('text-[14px] font-medium text-muted-foreground', props.class)">
    <slot />
  </label>
</template>
