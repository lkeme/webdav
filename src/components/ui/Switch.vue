<script setup>
import { SwitchRoot, SwitchThumb } from 'reka-ui';
import { cn } from '@/lib/utils';

const props = defineProps({
  modelValue: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  class: { type: [String, Array, Object], default: '' },
});
const emit = defineEmits(['update:modelValue', 'change']);

const onUpdate = (v) => {
  emit('update:modelValue', v);
  emit('change', v);
};
</script>

<template>
  <SwitchRoot
    :model-value="modelValue"
    :disabled="disabled"
    :class="cn('peer inline-flex h-[20px] w-[36px] shrink-0 cursor-pointer items-center rounded-full border border-transparent transition-colors duration-200 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/60 disabled:cursor-not-allowed disabled:opacity-50', modelValue ? 'bg-primary' : 'bg-input', props.class)"
    @update:model-value="onUpdate"
  >
    <SwitchThumb
      :class="cn('pointer-events-none block size-4 rounded-full bg-white shadow-sm ring-0 transition-transform duration-200', modelValue ? 'translate-x-[16px]' : 'translate-x-[2px]')"
    />
  </SwitchRoot>
</template>
