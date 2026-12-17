<script setup>
import { CheckboxRoot, CheckboxIndicator } from 'reka-ui';
import { Check } from '@lucide/vue';
import { cn } from '@/lib/utils';

const props = defineProps({
  modelValue: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  class: { type: [String, Array, Object], default: '' },
});
const emit = defineEmits(['update:modelValue', 'change']);
</script>

<template>
  <CheckboxRoot
    :model-value="modelValue"
    :disabled="disabled"
    :class="cn('peer size-4 shrink-0 rounded-[5px] border border-input bg-card shadow-xs transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50 disabled:opacity-50 data-[state=checked]:border-primary data-[state=checked]:bg-primary data-[state=checked]:text-primary-foreground', props.class)"
    @update:model-value="(v) => { emit('update:modelValue', v === true); emit('change', v === true); }"
  >
    <CheckboxIndicator class="flex items-center justify-center">
      <Check class="size-3" :stroke-width="3" />
    </CheckboxIndicator>
  </CheckboxRoot>
</template>
