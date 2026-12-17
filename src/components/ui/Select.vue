<script setup>
import { computed, ref, onMounted, onBeforeUnmount, useId } from 'vue';
import { Check, ChevronDown, Search } from '@lucide/vue';
import { cn } from '@/lib/utils';

const props = defineProps({
  modelValue: { type: [String, Number, null], default: null },
  options: { type: Array, default: () => [] }, // [{ value, label, hint?, icon? }]
  placeholder: { type: String, default: '请选择' },
  searchable: { type: Boolean, default: false },
  disabled: { type: Boolean, default: false },
  clearable: { type: Boolean, default: false },
  class: { type: [String, Array, Object], default: '' },
  size: { type: String, default: 'md' },
});
const emit = defineEmits(['update:modelValue', 'change']);
const listId = useId();

const open = ref(false);
const query = ref('');
const root = ref(null);
const activeIndex = ref(-1);

const selected = computed(() => props.options.find((o) => o.value === props.modelValue));
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return props.options;
  return props.options.filter((o) =>
    String(o.label ?? '').toLowerCase().includes(q) || String(o.hint ?? '').toLowerCase().includes(q)
  );
});

function toggle() {
  if (props.disabled) return;
  open.value = !open.value;
  if (open.value) {
    query.value = '';
    activeIndex.value = filtered.value.findIndex((o) => o.value === props.modelValue);
  }
}

function select(opt) {
  emit('update:modelValue', opt.value);
  emit('change', opt.value);
  open.value = false;
}

function clear(e) {
  e.stopPropagation();
  emit('update:modelValue', null);
  emit('change', null);
}

function onKeydown(e) {
  if (props.disabled) return;
  if (!open.value) {
    if (e.key === 'Enter' || e.key === ' ' || e.key === 'ArrowDown') {
      e.preventDefault();
      toggle();
    }
    return;
  }
  if (e.key === 'Escape') {
    e.preventDefault();
    open.value = false;
  } else if (e.key === 'ArrowDown') {
    e.preventDefault();
    activeIndex.value = Math.min(activeIndex.value + 1, filtered.value.length - 1);
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    activeIndex.value = Math.max(activeIndex.value - 1, 0);
  } else if (e.key === 'Enter') {
    e.preventDefault();
    const opt = filtered.value[activeIndex.value] ?? filtered.value[0];
    if (opt) select(opt);
  }
}

function onClickOutside(e) {
  if (root.value && !root.value.contains(e.target)) open.value = false;
}
onMounted(() => document.addEventListener('mousedown', onClickOutside));
onBeforeUnmount(() => document.removeEventListener('mousedown', onClickOutside));
</script>

<template>
  <div ref="root" class="relative" :class="props.class">
    <button
      type="button"
      :disabled="disabled"
      :aria-expanded="open"
      :aria-label="$attrs['aria-label']"
      :aria-controls="open ? listId : undefined"
      aria-haspopup="listbox"
      :class="cn(
        'flex w-full items-center justify-between gap-2 rounded-lg border border-input bg-card text-left text-[15px] text-foreground shadow-xs transition-[border-color,box-shadow] focus-visible:outline-none focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/25 disabled:cursor-not-allowed disabled:opacity-50',
        size === 'sm' ? 'h-7 px-2 text-[14px]' : 'h-8 px-2.5',
        open && 'border-ring ring-2 ring-ring/25'
      )"
      @click="toggle"
      @keydown="onKeydown"
    >
      <span class="flex min-w-0 items-center gap-1.5 truncate">
        <slot name="selected" :option="selected">
          <component v-if="selected?.icon" :is="selected.icon" class="size-3.5 shrink-0 text-muted-foreground" />
          <span v-if="selected" class="truncate">{{ selected.label }}</span>
          <span v-else class="truncate text-muted-foreground/70">{{ placeholder }}</span>
        </slot>
      </span>
      <span class="flex items-center gap-0.5">
        <span
          v-if="clearable && selected && !disabled"
          class="inline-flex size-4 items-center justify-center rounded text-muted-foreground/60 hover:text-foreground"
          @click="clear"
        >×</span>
        <ChevronDown :class="cn('size-3.5 shrink-0 text-muted-foreground transition-transform duration-150', open && 'rotate-180')" />
      </span>
    </button>

    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="opacity-0 -translate-y-1"
      enter-to-class="opacity-100 translate-y-0"
      leave-active-class="transition duration-100 ease-in"
      leave-from-class="opacity-100 translate-y-0"
      leave-to-class="opacity-0 -translate-y-1"
    >
      <div
        v-if="open"
        :id="listId"
        role="listbox"
        class="absolute left-0 top-[calc(100%+4px)] z-50 w-full min-w-[180px] overflow-hidden rounded-lg border border-border bg-popover p-1 text-popover-foreground shadow-xl"
      >
        <div v-if="searchable" class="relative mb-1">
          <Search class="pointer-events-none absolute left-2 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <input
            v-model="query"
            type="text"
            class="h-7 w-full rounded-md border border-input bg-card pl-7 pr-2 text-[14px] outline-none placeholder:text-muted-foreground/70 focus:border-ring"
            placeholder="搜索..."
            @keydown="onKeydown"
            @click.stop
          />
        </div>
        <div class="scroll-area max-h-[240px]">
          <button
            v-for="(opt, i) in filtered"
            :key="String(opt.value)"
            type="button"
            role="option"
            :aria-selected="opt.value === modelValue"
            :class="cn(
              'flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left text-[15px] transition-colors',
              i === activeIndex ? 'bg-secondary text-foreground' : 'hover:bg-secondary/70',
              opt.value === modelValue && 'text-primary'
            )"
            @mouseenter="activeIndex = i"
            @click="select(opt)"
          >
            <component v-if="opt.icon" :is="opt.icon" class="size-3.5 shrink-0 text-muted-foreground" />
            <span class="min-w-0 flex-1">
              <span class="block truncate">{{ opt.label }}</span>
              <span v-if="opt.hint" class="block truncate text-[13px] text-muted-foreground">{{ opt.hint }}</span>
            </span>
            <Check v-if="opt.value === modelValue" class="size-3.5 shrink-0 text-primary" />
          </button>
          <div v-if="!filtered.length" class="px-2 py-4 text-center text-[14px] text-muted-foreground">无匹配项</div>
        </div>
      </div>
    </Transition>
  </div>
</template>
