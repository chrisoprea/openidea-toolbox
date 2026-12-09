import { clearMocks } from '@tauri-apps/api/mocks'
import { afterEach, beforeEach } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { createMockBackend } from '@/lib/mock/backend'

beforeEach(() => {
  setActivePinia(createPinia())
  createMockBackend().install()
})

afterEach(() => clearMocks())
