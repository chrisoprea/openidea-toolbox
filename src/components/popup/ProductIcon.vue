<script setup lang="ts">
import { computed, ref, watch } from 'vue'

/**
 * Official product icon (`src/assets/products/<productKey>.png`, cropped to its tile). Falls back
 * to a generated mark — gradient tile with a monogram — when there is no icon or it fails to load.
 */
const props = defineProps<{ productKey: string; size?: number }>()

// Every `src/assets/products/<productKey>.png` is picked up automatically (docs/integrations.md).
const icons: Record<string, string> = Object.fromEntries(
  Object.entries(import.meta.glob<string>('@/assets/products/*.png', { eager: true, import: 'default' })).map(([path, url]) => [
    path.split('/').pop()!.replace(/\.png$/, ''),
    url,
  ]),
)
const marks: Record<string, { text: string; from: string; to: string }> = {
  openidea: { text: 'OI', from: '#7b6cff', to: '#38bdf8' },
  datacraft: { text: 'DC', from: '#10b9a0', to: '#84e1bc' },
  dotcraft: { text: 'DT', from: '#8b5cf6', to: '#ec6fb4' },
  crabcraft: { text: 'CC', from: '#f97316', to: '#f43f5e' },
}

const failed = ref(false)
watch(() => props.productKey, () => (failed.value = false))

const src = computed(() => (failed.value ? null : icons[props.productKey] ?? null))
/** Stable, distinct colours for products without an icon: hue derived from the key. */
function generated(key: string) {
  let h = 0
  for (const c of key) h = (h * 31 + c.charCodeAt(0)) % 360
  const text = key.replace(/[^a-z0-9]/gi, '').slice(0, 2).toUpperCase() || '?'
  return { text, from: `hsl(${h} 70% 62%)`, to: `hsl(${(h + 40) % 360} 70% 52%)` }
}
const mark = computed(() => marks[props.productKey] ?? generated(props.productKey))
const s = computed(() => props.size ?? 40)
</script>

<template>
  <span class="relative inline-block shrink-0" :style="{ width: `${s}px`, height: `${s}px` }" aria-hidden="true">
    <template v-if="src">
      <!-- Icons are cropped to their tile, so every product renders at the same visual size. -->
      <img
        :src="src"
        alt=""
        draggable="false"
        class="size-full rounded-[22%] object-contain select-none"
        :style="{ boxShadow: '0 4px 10px -4px rgb(0 0 0 / 0.45)' }"
        @error="failed = true"
      />
      <!-- Hairline so dark tiles keep an edge on the dark panel. -->
      <span class="pointer-events-none absolute inset-0 rounded-[22%] shadow-[inset_0_0_0_1px_rgb(255_255_255/0.09)]" />
    </template>
    <template v-else>
      <span
        class="absolute rounded-[28%]"
        :style="{ inset: 0, background: `linear-gradient(135deg, ${mark.from}, ${mark.to})`, boxShadow: `0 4px 10px -4px color-mix(in srgb, ${mark.from} 60%, transparent)` }"
      />
      <span
        class="absolute flex flex-col justify-between rounded-[22%] bg-[#121018]"
        :style="{ inset: `${s * 0.16}px`, padding: `${s * 0.08}px ${s * 0.1}px` }"
      >
        <span class="leading-none font-bold tracking-[-0.02em] text-white" :style="{ fontSize: `${s * 0.27}px` }">{{ mark.text }}</span>
        <span class="rounded-full bg-white/90" :style="{ width: `${s * 0.24}px`, height: `${Math.max(1.5, s * 0.045)}px` }" />
      </span>
    </template>
  </span>
</template>
