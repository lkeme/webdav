<script setup>
import { TooltipProvider, TooltipRoot, TooltipTrigger, TooltipContent, TooltipPortal } from 'reka-ui';

const props = defineProps({
  content: { type: String, default: '' },
  side: { type: String, default: 'top' },
  delay: { type: Number, default: 250 },
});
</script>

<template>
  <TooltipProvider :delay-duration="delay" :skip-delay-duration="0">
    <TooltipRoot>
      <TooltipTrigger as-child>
        <slot />
      </TooltipTrigger>
      <TooltipPortal>
        <TooltipContent
          :side="side"
          :side-offset="6"
          class="z-[60] max-w-[260px] rounded-md border border-border bg-popover px-2 py-1 text-[13.5px] leading-4 text-popover-foreground shadow-lg data-[state=delayed-open]:animate-fade-in"
        >
          {{ content }}
          <slot name="content" />
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  </TooltipProvider>
</template>
