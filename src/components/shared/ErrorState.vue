<script setup lang="ts">
import type { AppError } from '@/lib/ipc'

defineProps<{ error: AppError }>()
defineEmits<{ retry: [] }>()
</script>

<template>
  <div role="alert" class="rounded-md border border-red-300/60 bg-red-50 p-3 text-red-800 dark:bg-red-950/40 dark:text-red-200">
    <p class="font-medium">{{ error.message }}</p>
    <p class="text-xs opacity-70">{{ error.code }}</p>
    <button class="mt-2 text-xs underline" @click="$emit('retry')">{{ $t('common.retry') }}</button>
  </div>
</template>
