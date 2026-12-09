import { createRouter, createWebHashHistory } from 'vue-router'

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', redirect: '/tools' },
    { path: '/tools', name: 'tools', component: () => import('@/features/tools/ToolsTab.vue') },
    { path: '/projects', name: 'projects', component: () => import('@/features/projects/ProjectsTab.vue') },
    { path: '/settings', name: 'settings', component: () => import('@/features/settings/SettingsView.vue') },
  ],
})
