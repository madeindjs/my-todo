import { defineStore } from 'pinia'
import { ref } from 'vue'
import { ApiError, api, setUnauthorizedHandler } from '../api/client'
import { db } from '../db'
import type { User } from '../types'

export const useAuth = defineStore('auth', () => {
  /** The signed-in user, also cached locally so the app opens offline. */
  const me = ref<User | null>(null)
  /** False once the server has rejected the session. */
  const sessionValid = ref(true)
  const ready = ref(false)

  setUnauthorizedHandler(() => {
    sessionValid.value = false
  })

  async function init() {
    me.value = await db.getMe()
    try {
      const res = await api.me()
      if (me.value && me.value.id !== res.user.id) await db.reset()
      me.value = res.user
      sessionValid.value = true
      await db.setMe(res.user)
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) sessionValid.value = false
      // Network errors: stay signed in with the cached user (offline mode).
    } finally {
      ready.value = true
    }
  }

  async function login(username: string, password: string) {
    const { user } = await api.login(username, password)
    if (me.value && me.value.id !== user.id) await db.reset()
    me.value = user
    sessionValid.value = true
    await db.setMe(user)
  }

  async function logout() {
    try {
      await api.logout()
    } catch {
      /* offline: still forget local data */
    }
    await db.reset()
    me.value = null
  }

  return { me, sessionValid, ready, init, login, logout }
})
