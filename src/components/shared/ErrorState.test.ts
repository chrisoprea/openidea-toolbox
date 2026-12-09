import { describe, expect, it } from 'vitest'
import { mountWithI18n } from '@/test/mount'
import ErrorState from './ErrorState.vue'

describe('ErrorState', () => {
  it('shows the user message and code, and emits retry', async () => {
    const w = mountWithI18n(ErrorState, { props: { error: { code: 'IO_ERROR', message: 'Disk unavailable' } } })
    expect(w.text()).toContain('Disk unavailable')
    expect(w.text()).toContain('IO_ERROR')
    await w.find('button').trigger('click')
    expect(w.emitted('retry')).toHaveLength(1)
  })
})
