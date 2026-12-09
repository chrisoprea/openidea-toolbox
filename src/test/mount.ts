import { mount, type ComponentMountingOptions } from '@vue/test-utils'
import type { Component } from 'vue'
import { i18n } from '@/app/providers/i18n'

export function mountWithI18n<T extends Component>(component: T, options: ComponentMountingOptions<T> = {}) {
  return mount(component, { ...options, global: { plugins: [i18n], ...options.global } } as ComponentMountingOptions<T>)
}
