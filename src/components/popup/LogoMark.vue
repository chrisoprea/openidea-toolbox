<script setup lang="ts">
import { useTheme } from '@/composables/useTheme'
import { iconUrl, type IconKey } from '@/lib/icons'

/** One of the selectable Toolbox icons, in its version for the current theme. */
defineProps<{ icon: IconKey }>()
const { isDark } = useTheme()
</script>

<template>
  <img :src="iconUrl(icon, isDark)" alt="" draggable="false" />
</template>
