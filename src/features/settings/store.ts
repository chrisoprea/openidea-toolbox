import { defineStore } from 'pinia'
import { ref } from 'vue'
import { unwrap } from '@/lib/notify'
import type { SettingsDto } from '@/types/dto'
import { settingsApi } from './api'

export const useSettingsStore = defineStore('settings', () => {
  const settings = ref<SettingsDto | null>(null)
  const saving = ref(false)

  async function load() {
    settings.value = unwrap(await settingsApi.get())
  }

  async function save(next: SettingsDto) {
    saving.value = true
    const res = unwrap(await settingsApi.update(next), 'Settings saved')
    saving.value = false
    if (res) settings.value = res
    return !!res
  }

  return { settings, saving, load, save }
})
