<script setup>
import { AlertDialogRoot, AlertDialogOverlay, AlertDialogContent, AlertDialogTitle, AlertDialogDescription, AlertDialogCancel, AlertDialogAction } from 'reka-ui';
import { buttonVariants } from '@/lib/cn';

const props = defineProps({
  open: { type: Boolean, default: false },
  title: { type: String, default: '确认操作' },
  description: { type: String, default: '' },
  confirmText: { type: String, default: '确定' },
  cancelText: { type: String, default: '取消' },
  destructive: { type: Boolean, default: false },
  loading: { type: Boolean, default: false },
});
const emit = defineEmits(['update:open', 'confirm', 'cancel']);
</script>

<template>
  <AlertDialogRoot :open="open" @update:open="(v) => emit('update:open', v)">
    <AlertDialogOverlay class="fixed inset-0 z-[70] bg-black/45 backdrop-blur-[2px] data-[state=open]:animate-fade-in" />
    <AlertDialogContent class="ui-pop fixed left-1/2 top-1/2 z-[70] w-[calc(100vw-32px)] max-w-[400px] -translate-x-1/2 -translate-y-1/2 rounded-xl border border-border bg-popover p-5 text-popover-foreground shadow-2xl focus:outline-none">
      <AlertDialogTitle class="text-[15.5px] font-semibold">{{ title }}</AlertDialogTitle>
      <AlertDialogDescription v-if="description || $slots.description" class="mt-1.5 text-[15px] leading-5 text-muted-foreground">
        <slot name="description">{{ description }}</slot>
      </AlertDialogDescription>
      <div class="mt-5 flex justify-end gap-2">
        <AlertDialogCancel :class="buttonVariants({ variant: 'outline' })" @click="emit('cancel')">
          {{ cancelText }}
        </AlertDialogCancel>
        <AlertDialogAction
          :class="buttonVariants({ variant: destructive ? 'destructive' : 'default' })"
          :disabled="loading"
          @click="(e) => { e.preventDefault(); emit('confirm'); }"
        >
          <span v-if="loading" class="inline-block size-3.5 animate-spin rounded-full border-2 border-current border-t-transparent"></span>
          {{ confirmText }}
        </AlertDialogAction>
      </div>
    </AlertDialogContent>
  </AlertDialogRoot>
</template>
