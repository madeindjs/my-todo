<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { engine } from '../sync'
import Icon from './Icon.vue'

const online = ref(navigator.onLine)
const update = () => (online.value = navigator.onLine)
window.addEventListener('online', update)
window.addEventListener('offline', update)
onBeforeUnmount(() => {
  window.removeEventListener('online', update)
  window.removeEventListener('offline', update)
})
const s = engine.state
</script>

<template>
  <button
    type="button"
    class="btn border-transparent"
    :title="s.lastError ?? (s.lastSyncAt ? `Synced ${new Date(s.lastSyncAt).toLocaleTimeString()}` : 'Not synced yet')"
    @click="engine.sync()"
  >
    <Icon v-if="!online" name="cloud-off" />
    <Icon v-else name="sync" :class="{ 'animate-spin': s.syncing }" />
    <span v-if="!online" class="text-xs">Offline</span>
    <span v-if="s.pending" class="chip bg-amber-100 text-amber-900 dark:bg-amber-900 dark:text-amber-100">{{ s.pending }} pending</span>
    <span v-else-if="online && s.lastError" class="text-xs text-red-600">Sync error</span>
  </button>
</template>
