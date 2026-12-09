<script setup lang="ts">
import { DialogContent, DialogDescription, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'

const open = defineModel<boolean>('open', { default: false })
defineProps<{ title: string; description?: string }>()
</script>

<template>
  <DialogRoot v-model:open="open">
    <DialogPortal>
      <DialogOverlay class="anim-fade fixed inset-0 z-40 bg-black/45 backdrop-blur-[2px]" />
      <DialogContent class="floating anim-sheet fixed inset-0 z-50 m-auto h-fit w-[22rem] max-w-[calc(100vw-32px)] p-5">
        <DialogTitle class="text-[15px] font-semibold tracking-[-0.015em]">{{ title }}</DialogTitle>
        <DialogDescription v-if="description" class="mt-1.5 leading-relaxed text-fg-muted">{{ description }}</DialogDescription>
        <div v-if="$slots.default" class="mt-4"><slot /></div>
        <div v-if="$slots.footer" class="mt-5 flex justify-end gap-2"><slot name="footer" /></div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
