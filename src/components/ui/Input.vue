<script setup>
import { inputClass } from '@/lib/cn';
import { cn } from '@/lib/utils';
const props = defineProps({ class: { type: [String, Array, Object], default: '' }, modelValue: { type: [String, Number], default: '' } });
const emit = defineEmits(['update:modelValue']);
</script>

<template>
  <input
    :class="cn(inputClass, props.class)"
    :value="modelValue"
    @input="emit('update:modelValue', $event.target.value)"
  />
</template>
