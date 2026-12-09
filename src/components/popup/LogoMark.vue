<script setup lang="ts">
/** Toolbox mark: an open box with its lid lifted. Source: design/mark.svg. */
</script>

<template>
  <svg viewBox="0 0 64 64" aria-hidden="true">
    <defs>
    <linearGradient id="ot-l" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#9483ff"/><stop offset="1" stop-color="#5a45de"/></linearGradient>
    <linearGradient id="ot-r" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#52b0ff"/><stop offset="1" stop-color="#3866ee"/></linearGradient>
    <linearGradient id="ot-t" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ffa3d8"/><stop offset=".5" stop-color="#cf93ff"/><stop offset="1" stop-color="#8f80ff"/></linearGradient>
  </defs>
  <g stroke-linejoin="round" stroke-width="3">
    <path d="M32 13.5 59 27 32 40.5 5 27Z" fill="#191430" stroke="#191430"/>
    <path d="M5 27 32 40.5V61L5 47.5Z" fill="url(#ot-l)" stroke="url(#ot-l)"/>
    <path d="M59 27 32 40.5V61L59 47.5Z" fill="url(#ot-r)" stroke="url(#ot-r)"/>
    <path d="M32 3 59 16.5 32 30 5 16.5Z" fill="url(#ot-t)" stroke="url(#ot-t)"/>
  </g>
  <path d="M32 41V60.5" stroke="#fff" stroke-opacity=".3" stroke-width="1.3" stroke-linecap="round"/>
  </svg>
</template>
