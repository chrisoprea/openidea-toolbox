<script setup lang="ts">
import { ref, watch } from 'vue'
import Button from '@/components/ui/Button.vue'
import Dialog from '@/components/ui/Dialog.vue'
import Input from '@/components/ui/Input.vue'
import type { ProjectDto } from '@/types/dto'
import { useProjectStore } from '../store'

const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ project: ProjectDto | null }>()
const store = useProjectStore()

const name = ref('')
const description = ref('')
const tags = ref('')
const groupIds = ref<string[]>([])

watch(() => props.project, (p) => {
  if (!p) return
  name.value = p.name
  description.value = p.description ?? ''
  tags.value = p.tags.join(', ')
  groupIds.value = [...p.groupIds]
}, { immediate: true })

async function save() {
  if (!props.project) return
  const ok = await store.update({
    id: props.project.id,
    name: name.value,
    description: description.value.trim() || null,
    tags: tags.value.split(',').map((t) => t.trim()).filter(Boolean),
    groupIds: groupIds.value,
  })
  if (ok) open.value = false
}
</script>

<template>
  <Dialog v-model:open="open" :title="$t('projects.edit.title')" :description="project?.path">
    <form class="flex flex-col gap-3" @submit.prevent="save">
      <label class="flex flex-col gap-1">{{ $t('projects.edit.name') }}<Input v-model="name" required /></label>
      <label class="flex flex-col gap-1">{{ $t('projects.edit.description') }}
        <textarea v-model="description" rows="2" class="rounded-md border border-border bg-surface p-2 outline-none focus:border-accent" />
      </label>
      <label class="flex flex-col gap-1">{{ $t('projects.edit.tags') }}<Input v-model="tags" :placeholder="$t('projects.edit.tagsHint')" /></label>
      <fieldset v-if="store.groups.length" class="flex flex-col gap-1">
        <legend class="mb-1">{{ $t('projects.edit.groups') }}</legend>
        <label v-for="g in store.groups" :key="g.id" class="flex items-center gap-2">
          <input v-model="groupIds" type="checkbox" :value="g.id" class="accent-accent" /> {{ g.name }}
        </label>
      </fieldset>
      <div class="mt-2 flex justify-end gap-2">
        <Button @click="open = false">{{ $t('common.cancel') }}</Button>
        <Button type="submit" variant="primary">{{ $t('common.save') }}</Button>
      </div>
    </form>
  </Dialog>
</template>
