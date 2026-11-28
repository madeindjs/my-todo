<script setup lang="ts">
import { watch } from 'vue'
import { useAuth } from './stores/auth'
import { startAutoSync } from './sync'

const auth = useAuth()

// Sync only once a user is known; keeps working offline with the cached user.
watch(
  () => auth.me,
  (me) => {
    if (me) startAutoSync()
  },
  { immediate: true },
)
</script>

<template>
  <div v-if="auth.me && !auth.sessionValid" class="bg-amber-100 px-4 py-2 text-center text-sm text-amber-900 dark:bg-amber-900 dark:text-amber-100">
    Your session has expired. Your changes are kept on this device.
    <RouterLink to="/login" class="font-medium underline">Sign in again</RouterLink>
  </div>
  <RouterView />
</template>
