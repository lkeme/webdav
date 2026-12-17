<script setup>
import { computed } from 'vue';
import { cn } from '@/lib/utils';

const props = defineProps({
  variant: { type: String, default: 'neutral' },
  class: { type: [String, Array, Object], default: '' },
});

const styles = {
  neutral: 'bg-secondary text-secondary-foreground border-border/70',
  primary: 'bg-accent text-accent-foreground border-accent-foreground/15',
  success: 'bg-success/12 text-success border-success/25 dark:bg-success/15',
  warning: 'bg-warning/15 text-warning border-warning/40 dark:text-warning',
  danger: 'bg-destructive/10 text-destructive border-destructive/25',
  outline: 'bg-transparent text-foreground border-border',
};

const cls = computed(() => cn(
  'inline-flex items-center gap-1 rounded-md border px-1.5 h-6 text-[13px] font-medium leading-none whitespace-nowrap',
  styles[props.variant] || styles.neutral,
  props.class
));
</script>

<template>
  <span :class="cls"><slot /></span>
</template>
