import { usePreferredDark, useStorage } from '@vueuse/core'
import { computed, watchEffect } from 'vue'

export type Theme = 'light' | 'dark' | 'system'

export function useTheme() {
  const theme = useStorage<Theme>('toolbox.theme', 'dark')
  const prefersDark = usePreferredDark()
  const isDark = computed(() => theme.value === 'dark' || (theme.value === 'system' && prefersDark.value))
  watchEffect(() => document.documentElement.classList.toggle('dark', isDark.value))
  return { theme, isDark }
}
