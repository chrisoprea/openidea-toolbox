<script setup lang="ts">
import { useScanStore } from '../scanStore'

const scan = useScanStore()
</script>

<template>
  <Transition name="view">
    <div v-if="scan.progress" role="status" class="panel flex shrink-0 items-center gap-3 px-3.5 py-2.5">
      <span class="relative grid size-7 place-items-center">
        <span class="absolute inset-0 animate-ping rounded-full bg-accent/25" />
        <span class="size-2.5 rounded-full bg-accent" />
      </span>
      <div class="min-w-0 flex-1">
        <div class="text-[13px] font-medium">{{ $t('projects.scan.running', { found: scan.progress.found, dirs: scan.progress.visitedDirs }) }}</div>
        <div class="text-sub truncate">{{ scan.progress.currentPath }}</div>
      </div>
      <button class="pill pill-plain" @click="scan.cancel()">{{ $t('common.cancel') }}</button>
    </div>
  </Transition>
</template>
