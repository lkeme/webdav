<script setup>
defineProps({
  size: { type: Number, default: 26 },
  active: { type: Boolean, default: true },
});
</script>

<template>
  <svg
    :width="size"
    :height="size"
    viewBox="0 0 64 64"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    class="shrink-0"
    aria-hidden="true"
  >
    <defs>
      <linearGradient id="wd-brand-grad" x1="6" y1="6" x2="58" y2="58" gradientUnits="userSpaceOnUse">
        <stop offset="0%" stop-color="#1d4ed8" />
        <stop offset="55%" stop-color="#2563eb" />
        <stop offset="100%" stop-color="#0ea5e9" />
      </linearGradient>
    </defs>
    <!-- Squircle Backdrop -->
    <rect x="3" y="3" width="58" height="58" rx="15" fill="url(#wd-brand-grad)" />
    <rect x="3.75" y="3.75" width="56.5" height="56.5" rx="14.25" stroke="white" stroke-opacity="0.22" stroke-width="1.5" />
    <!-- Folder Back Tab -->
    <rect x="14" y="15.5" width="22" height="10" rx="3.2" fill="white" fill-opacity="0.38" />
    <!-- Folder Body -->
    <rect x="14" y="20.5" width="36" height="27" rx="5.5" fill="white" fill-opacity="0.98" />
    <!-- Bidirectional Flow Arrows -->
    <path
      d="M22.5 30.5H40M36.5 27L40.5 30.5L36.5 34"
      stroke="#1e58e0"
      stroke-width="2.9"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path
      d="M41.5 38H24M27.5 34.5L23.5 38L27.5 41.5"
      stroke="#1e58e0"
      stroke-width="2.9"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <!-- Active Status Dot -->
    <circle cx="47.5" cy="18.5" r="3.4" :fill="active ? '#34d399' : '#94a3b8'" />
  </svg>
</template>
