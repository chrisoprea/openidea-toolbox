import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { router } from './app/router'
import { i18n } from './app/providers/i18n'
import './assets/main.css'

async function bootstrap() {
  // Outside Tauri (browser preview, Playwright) the UI runs against the in-memory mock backend.
  if (!('__TAURI_INTERNALS__' in window)) {
    const { createMockBackend } = await import('./lib/mock/backend')
    createMockBackend().install()
  }
  createApp(App).use(createPinia()).use(router).use(i18n).mount('#app')
}

void bootstrap()
