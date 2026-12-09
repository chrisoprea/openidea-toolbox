<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { cva } from 'class-variance-authority'
import { cn } from '@/lib/utils'

const button = cva(
  'inline-flex items-center justify-center gap-1.5 font-semibold tracking-[-0.005em] whitespace-nowrap transition-[background-color,filter] duration-120 ease-[var(--ease-out-soft)] active:brightness-[0.88] focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent disabled:pointer-events-none disabled:opacity-45 [&_svg]:size-[15px] [&_svg]:shrink-0',
  {
    variants: {
      variant: {
        primary: 'bg-accent text-white hover:brightness-110',
        secondary: 'bg-fill text-fg hover:bg-fill-strong',
        ghost: 'text-fg-muted hover:bg-fill hover:text-fg',
        danger: 'bg-danger text-white hover:brightness-110',
      },
      size: { sm: 'h-7 rounded-lg px-3 text-[12.5px]', md: 'h-8 rounded-[9px] px-3.5 text-[13px]', icon: 'size-8 rounded-lg' },
    },
    defaultVariants: { variant: 'secondary', size: 'md' },
  },
)

type Props = { variant?: 'primary' | 'secondary' | 'ghost' | 'danger'; size?: 'sm' | 'md' | 'icon'; class?: HTMLAttributes['class']; type?: 'button' | 'submit'; disabled?: boolean }
const props = withDefaults(defineProps<Props>(), { type: 'button' })
</script>

<template>
  <button :type="props.type" :disabled="props.disabled" :class="cn(button({ variant, size }), props.class)">
    <slot />
  </button>
</template>
