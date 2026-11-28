<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import { ApiError } from '../api/client'
import { useAuth } from '../stores/auth'
import { scheduleSync } from '../sync'

const auth = useAuth()
const router = useRouter()
const username = ref(auth.me?.username ?? '')
const password = ref('')
const error = ref('')
const busy = ref(false)

async function submit() {
  error.value = ''
  busy.value = true
  try {
    await auth.login(username.value.trim(), password.value)
    scheduleSync(0)
    await router.replace('/')
  } catch (e) {
    error.value =
      e instanceof ApiError && e.status === 401
        ? 'Wrong username or password.'
        : 'Cannot reach the server. Check your connection.'
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <main class="mx-auto flex min-h-screen max-w-sm flex-col justify-center p-6">
    <h1 class="mb-6 text-2xl font-semibold">My Todo</h1>
    <form class="space-y-4" @submit.prevent="submit">
      <label class="block">
        <span class="text-sm text-gray-600 dark:text-gray-400">Username</span>
        <input v-model="username" autocomplete="username" autocapitalize="none" required class="input mt-1" />
      </label>
      <label class="block">
        <span class="text-sm text-gray-600 dark:text-gray-400">Password</span>
        <input v-model="password" type="password" autocomplete="current-password" required class="input mt-1" />
      </label>
      <p v-if="error" class="text-sm text-red-600">{{ error }}</p>
      <button type="submit" :disabled="busy" class="btn-primary w-full">Sign in</button>
    </form>
    <p class="mt-6 text-xs text-gray-500">No account? Ask whoever runs the server to create one.</p>
  </main>
</template>
