<script setup>
import { DialogRoot } from 'reka-ui';

const props = defineProps({
  open: { type: Boolean, default: false },
});
const emit = defineEmits(['update:open']);
</script>

<template>
  <DialogRoot :open="open" @update:open="(v) => emit('update:open', v)">
    <slot />
  </DialogRoot>
</template>
