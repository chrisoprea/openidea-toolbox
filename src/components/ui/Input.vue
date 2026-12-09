<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'

const model = defineModel<string | number>({ default: '' })
const props = defineProps<{ class?: HTMLAttributes['class'] }>()
</script>

<template>
  <input
    v-model="model"
    :class="cn('h-8 w-full rounded-[9px] bg-fill px-3 outline-none ring-accent/60 transition-shadow placeholder:text-fg-faint focus:ring-2', props.class)"
  />
</template>
