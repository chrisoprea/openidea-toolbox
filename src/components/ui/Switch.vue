<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'reka-ui'
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <SwitchRoot
    v-model="model"
    class="relative inline-flex h-[22px] w-[38px] shrink-0 items-center rounded-full bg-fill-strong transition-colors duration-200 data-[state=checked]:bg-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
  >
    <SwitchThumb
      class="block size-[18px] translate-x-[2px] rounded-full bg-white shadow-[0_2px_4px_rgb(0_0_0/0.25)] transition-transform duration-300 ease-[var(--ease-ios)] data-[state=checked]:translate-x-[18px]"
    />
  </SwitchRoot>
</template>
