import { createRouter, createWebHistory } from 'vue-router'
import { useAuth } from './stores/auth'
import TaskListView from './views/TaskListView.vue'

export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'tasks', component: TaskListView },
    { path: '/login', name: 'login', component: () => import('./views/LoginView.vue') },
    { path: '/settings', name: 'settings', component: () => import('./views/SettingsView.vue') },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

router.beforeEach(async (to) => {
  const auth = useAuth()
  if (!auth.ready) await auth.init()
  if (!auth.me && to.name !== 'login') return { name: 'login' }
  if (auth.me && auth.sessionValid && to.name === 'login') return { name: 'tasks' }
})
