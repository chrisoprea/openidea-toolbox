<script setup lang="ts">
import Button from './Button.vue'
import Dialog from './Dialog.vue'

const open = defineModel<boolean>('open', { default: false })
defineProps<{ title: string; description: string; confirmLabel?: string; danger?: boolean }>()
const emit = defineEmits<{ confirm: [] }>()

function confirm() {
  emit('confirm')
  open.value = false
}
</script>

<template>
  <Dialog v-model:open="open" :title="title" :description="description">
    <template #footer>
      <Button @click="open = false">{{ $t('common.cancel') }}</Button>
      <Button :variant="danger ? 'danger' : 'primary'" @click="confirm">{{ confirmLabel ?? $t('common.confirm') }}</Button>
    </template>
  </Dialog>
</template>
