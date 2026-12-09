<script setup lang="ts" generic="T extends string">
import {
  SelectContent, SelectItem, SelectItemIndicator, SelectItemText, SelectPortal, SelectRoot,
  SelectTrigger, SelectValue, SelectViewport,
} from 'reka-ui'
import { Check, ChevronDown } from 'lucide-vue-next'
import { menuCollisionPadding, menuItemClass } from './menu'

/**
 * Drawn inside the popup. A native <select> opens its list in a separate window on Linux:
 * the popup loses focus and hides.
 */
defineProps<{ options: { value: T; label: string }[]; label?: string }>()
const model = defineModel<T>()
</script>

<template>
  <SelectRoot v-model="model">
    <SelectTrigger class="field inline-flex items-center gap-1.5" :aria-label="label">
      <SelectValue />
      <ChevronDown class="size-3.5 text-fg-muted" />
    </SelectTrigger>
    <SelectPortal>
      <SelectContent
        class="floating anim-pop z-50 min-w-[var(--reka-select-trigger-width)] p-1"
        position="popper"
        align="end"
        :side-offset="4"
        :collision-padding="menuCollisionPadding"
      >
        <SelectViewport>
          <SelectItem v-for="o in options" :key="o.value" :value="o.value" :class="[menuItemClass, 'pr-7 relative']">
            <SelectItemText>{{ o.label }}</SelectItemText>
            <SelectItemIndicator class="absolute right-2"><Check /></SelectItemIndicator>
          </SelectItem>
        </SelectViewport>
      </SelectContent>
    </SelectPortal>
  </SelectRoot>
</template>
