<script setup>
import { DialogContent, DialogTitle, DialogDescription, DialogClose } from 'reka-ui';
import { X } from '@lucide/vue';
import { cn } from '@/lib/utils';

const props = defineProps({
  class: { type: [String, Array, Object], default: '' },
  width: { type: String, default: '560px' },
  title: { type: String, default: '' },
  description: { type: String, default: '' },
  hideClose: { type: Boolean, default: false },
});
</script>

<template>
  <DialogContent
    :class="cn('ui-pop fixed left-1/2 top-1/2 z-50 max-h-[86vh] w-[calc(100vw-32px)] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-xl border border-border bg-popover text-popover-foreground shadow-2xl focus:outline-none flex flex-col', props.class)"
    :style="{ maxWidth: width }"
  >
    <div class="flex items-start justify-between gap-4 border-b border-border px-5 py-3.5">
      <div class="min-w-0">
        <DialogTitle class="text-[15.5px] font-semibold leading-5">{{ title }}<slot name="title" /></DialogTitle>
        <DialogDescription v-if="description || $slots.description" class="mt-0.5 text-[14px] text-muted-foreground">
          <slot name="description">{{ description }}</slot>
        </DialogDescription>
      </div>
      <DialogClose v-if="!hideClose" class="inline-flex size-7 shrink-0 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-secondary hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50" aria-label="关闭">
        <X class="size-4" />
      </DialogClose>
    </div>
    <div class="scroll-area flex-1 px-5 py-4">
      <slot />
    </div>
    <div v-if="$slots.footer" class="flex items-center justify-end gap-2 border-t border-border bg-secondary/35 px-5 py-3">
      <slot name="footer" />
    </div>
  </DialogContent>
</template>
