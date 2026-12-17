<script setup>
import { computed } from 'vue';
import { buttonVariants } from '@/lib/cn';
import { cn } from '@/lib/utils';

const props = defineProps({
  variant: { type: String, default: 'default' },
  size: { type: String, default: 'default' },
  type: { type: String, default: 'button' },
  disabled: { type: Boolean, default: false },
  loading: { type: Boolean, default: false },
  class: { type: [String, Array, Object], default: '' },
});

const classes = computed(() =>
  cn(buttonVariants({ variant: props.variant, size: props.size }), props.class)
);
</script>

<template>
  <button :type="type" :class="classes" :disabled="disabled || loading" :aria-busy="loading || undefined">
    <span v-if="loading" class="inline-block size-3.5 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
    <slot name="icon-left" />
    <slot />
    <slot name="icon-right" />
  </button>
</template>
