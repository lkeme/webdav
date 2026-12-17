<script setup>
import { ref, watch } from 'vue';
import QRCode from 'qrcode';

const props = defineProps({
  value: { type: String, required: true },
  size: { type: Number, default: 132 },
});

const svgMarkup = ref('');

watch(
  () => props.value,
  async (val) => {
    if (!val) {
      svgMarkup.value = '';
      return;
    }
    try {
      svgMarkup.value = await QRCode.toString(val, {
        type: 'svg',
        margin: 1,
        width: props.size,
        color: {
          dark: '#0f172a',
          light: '#ffffff',
        },
      });
    } catch (_) {
      svgMarkup.value = '';
    }
  },
  { immediate: true }
);
</script>

<template>
  <div
    v-if="svgMarkup"
    class="inline-flex items-center justify-center overflow-hidden rounded-xl border border-border bg-white p-2 shadow-xs"
    :style="{ width: `${size + 16}px`, height: `${size + 16}px` }"
    v-html="svgMarkup"
  ></div>
</template>
