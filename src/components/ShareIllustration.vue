<script setup>
defineProps({
  running: Boolean,
  connections: { type: Number, default: 0 },
  https: { type: Boolean, default: false },
});
</script>

<template>
  <svg
    class="w-[280px] shrink-0 select-none text-muted-foreground lg:w-[320px]"
    viewBox="0 0 340 200"
    fill="none"
    aria-hidden="true"
  >
    <defs>
      <radialGradient id="hub-glow" cx="50%" cy="50%" r="50%">
        <stop offset="0%" stop-color="var(--primary)" stop-opacity="0.24" />
        <stop offset="100%" stop-color="var(--primary)" stop-opacity="0" />
      </radialGradient>
      <pattern id="bridge-dots" width="16" height="16" patternUnits="userSpaceOnUse">
        <circle cx="1.5" cy="1.5" r="0.8" fill="currentColor" opacity="0.16" />
      </pattern>
    </defs>

    <!-- Subtle dotted canvas -->
    <rect x="4" y="4" width="332" height="192" rx="22" fill="url(#bridge-dots)" />

    <!-- Ambient hub glow when active -->
    <circle v-if="running" cx="170" cy="96" r="78" fill="url(#hub-glow)" />

    <!-- Signal Bridges -->
    <path
      d="M78 96 C 105 96, 112 96, 134 96"
      :stroke="running ? 'var(--primary)' : 'currentColor'"
      :stroke-opacity="running ? '0.65' : '0.25'"
      stroke-width="1.75"
      :class="running ? 'signal-line-active' : ''"
    />
    <path
      d="M206 96 C 228 96, 232 68, 256 68"
      :stroke="running ? 'var(--success)' : 'currentColor'"
      :stroke-opacity="running ? '0.65' : '0.25'"
      stroke-width="1.75"
      :class="running ? 'signal-line-active' : ''"
    />
    <path
      d="M206 96 C 228 96, 232 126, 256 126"
      :stroke="running ? 'var(--primary)' : 'currentColor'"
      :stroke-opacity="running ? '0.55' : '0.22'"
      stroke-width="1.75"
      :class="running ? 'signal-line-active' : ''"
    />

    <!-- Left Node: Local Storage -->
    <g>
      <rect x="24" y="68" width="54" height="56" rx="14" fill="var(--card)" stroke="var(--border)" stroke-width="1.2" />
      <rect x="34" y="80" width="34" height="10" rx="3" fill="var(--secondary)" />
      <rect x="34" y="95" width="34" height="10" rx="3" fill="var(--secondary)" />
      <circle cx="40" cy="85" r="2" :fill="running ? 'var(--success)' : 'var(--muted-foreground)'" />
      <circle cx="40" cy="100" r="2" fill="var(--primary)" opacity="0.7" />
      <text x="51" y="116" text-anchor="middle" fill="currentColor" font-family="var(--font-mono)" font-size="8.5" opacity="0.65">LOCAL</text>
    </g>

    <!-- Center Hub: WebDAV Core -->
    <g>
      <circle
        cx="170"
        cy="96"
        r="38"
        fill="var(--card)"
        :stroke="running ? 'var(--primary)' : 'var(--border)'"
        stroke-width="1.5"
      />
      <circle
        cx="170"
        cy="96"
        r="45"
        fill="none"
        :stroke="running ? 'var(--primary)' : 'var(--border)'"
        :stroke-opacity="running ? '0.22' : '0.4'"
        stroke-dasharray="3 4"
      />
      <!-- Folder/Bridge icon -->
      <path
        d="M156 89a3 3 0 0 1 3-3h6l2.5 2.5H181a3 3 0 0 1 3 3v12a3 3 0 0 1-3 3h-22a3 3 0 0 1-3-3Z"
        :fill="running ? 'var(--accent)' : 'var(--secondary)'"
        :stroke="running ? 'var(--primary)' : 'currentColor'"
        stroke-width="1.5"
      />
      <path
        d="M165 98h10m-3.5-3.5L175 98l-3.5 3.5"
        :stroke="running ? 'var(--primary)' : 'currentColor'"
        stroke-width="1.6"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </g>

    <!-- Right Top Node: Desktop Client -->
    <g>
      <rect x="256" y="44" width="58" height="44" rx="11" fill="var(--card)" stroke="var(--border)" stroke-width="1.2" />
      <rect x="263" y="51" width="44" height="24" rx="4" fill="var(--secondary)" />
      <path d="M276 81h18" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" opacity="0.45" />
      <path d="M278 63l5 4 9-9" :stroke="running ? 'var(--success)' : 'currentColor'" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" opacity="0.85" />
    </g>

    <!-- Right Bottom Node: Mobile Client -->
    <g>
      <rect x="264" y="104" width="42" height="52" rx="10" fill="var(--card)" stroke="var(--border)" stroke-width="1.2" />
      <rect x="270" y="111" width="30" height="34" rx="4" fill="var(--secondary)" />
      <circle cx="285" cy="150" r="1.8" fill="currentColor" opacity="0.45" />
      <path d="M278 128h14" :stroke="running ? 'var(--primary)' : 'currentColor'" stroke-width="1.8" stroke-linecap="round" opacity="0.7" />
      <path d="M278 134h9" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" opacity="0.35" />
    </g>

    <!-- Bottom Status Chip -->
    <g>
      <rect x="122" y="158" width="96" height="24" rx="12" fill="var(--card)" stroke="var(--border)" stroke-width="1" />
      <circle cx="136" cy="170" r="3" :fill="running ? 'var(--success)' : 'var(--muted-foreground)'" />
      <text x="145" y="173.5" fill="currentColor" font-family="var(--font-mono)" font-size="9.5" opacity="0.78">
        {{ running ? (https ? 'TLS · ' : 'DAV · ') + connections + ' CONN' : 'STANDBY' }}
      </text>
    </g>
  </svg>
</template>
