<script setup lang="ts">
import {
  DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuSeparator,
  DropdownMenuSub, DropdownMenuSubContent, DropdownMenuSubTrigger, DropdownMenuTrigger,
} from 'reka-ui'
import { ChevronRight } from 'lucide-vue-next'
import { menuCollisionPadding, menuContentClass as content, menuItemClass as item, type MenuEntry } from './menu'

defineProps<{ items: MenuEntry[]; defaultOpen?: boolean }>()
defineEmits<{ 'update:open': [open: boolean] }>()
</script>

<template>
  <DropdownMenuRoot :modal="false" :default-open="defaultOpen" @update:open="$emit('update:open', $event)">
    <DropdownMenuTrigger as-child><slot /></DropdownMenuTrigger>
    <DropdownMenuPortal>
      <DropdownMenuContent :class="content" align="end" :side-offset="6" :collision-padding="menuCollisionPadding">
        <template v-for="(entry, i) in items" :key="i">
          <DropdownMenuSeparator v-if="entry.kind === 'separator'" class="mx-2 my-1 h-px bg-separator" />
          <DropdownMenuSub v-else-if="entry.children?.length">
            <DropdownMenuSubTrigger :class="item">
              <component :is="entry.icon" v-if="entry.icon" />{{ entry.label }}<ChevronRight class="ml-auto" />
            </DropdownMenuSubTrigger>
            <DropdownMenuPortal>
              <DropdownMenuSubContent :class="content" :side-offset="4" :collision-padding="menuCollisionPadding">
                <DropdownMenuItem v-for="child in entry.children" :key="child.label" :class="item" @select="child.action?.()">
                  {{ child.label }}
                </DropdownMenuItem>
              </DropdownMenuSubContent>
            </DropdownMenuPortal>
          </DropdownMenuSub>
          <DropdownMenuItem
            v-else
            :class="[item, entry.danger && '!text-danger [&_svg]:!text-danger']"
            :disabled="entry.disabled"
            @select="entry.action?.()"
          >
            <component :is="entry.icon" v-if="entry.icon" />{{ entry.label }}
          </DropdownMenuItem>
        </template>
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>
