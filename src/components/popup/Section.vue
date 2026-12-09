<script setup lang="ts">
import { ref } from 'vue'
import { ChevronRight } from 'lucide-vue-next'

/** Grouped panel with a title; optionally collapsible with a smooth height animation. */
const props = withDefaults(defineProps<{ title: string; collapsible?: boolean; defaultOpen?: boolean; count?: number }>(), { defaultOpen: true })
const open = ref(props.defaultOpen)
</script>

<template>
  <section class="panel shrink-0 overflow-hidden">
    <button
      v-if="collapsible"
      class="text-section flex w-full items-center gap-1.5 px-4 pt-3 pb-2.5 text-left transition-colors hover:text-fg"
      :aria-expanded="open"
      @click="open = !open"
    >
      <ChevronRight class="size-3.5 transition-transform duration-300 ease-[var(--ease-ios)]" :class="open && 'rotate-90'" />
      {{ title }}
      <span v-if="count" class="text-fg-faint">{{ count }}</span>
    </button>
    <h2 v-else class="text-section flex items-center gap-1.5 px-4 pt-3 pb-1.5">
      {{ title }}<span v-if="count" class="text-fg-faint">{{ count }}</span>
    </h2>
    <div
      class="grid transition-[grid-template-rows,opacity] duration-300 ease-[var(--ease-ios)]"
      :class="!collapsible || open ? 'grid-rows-[1fr] opacity-100' : 'grid-rows-[0fr] opacity-0'"
    >
      <div class="min-h-0 overflow-hidden" :inert="collapsible && !open">
        <div class="px-1.5 pb-1.5"><slot /></div>
      </div>
    </div>
  </section>
</template>
