<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { ApiError, api } from '../api/client'
import { db } from '../db'
import { describeEvent, relativeTime } from '../tasks/describe'
import type { TaskEvent } from '../types'

const props = defineProps<{ taskId: string; pending: boolean }>()
const events = ref<TaskEvent[]>([])
const offline = ref(false)

const viaLabel = { web: 'web', api: 'API', mcp: 'MCP' } as const

async function load() {
  try {
    events.value = await api.history(props.taskId)
    await db.history.put({ task_id: props.taskId, events: events.value })
  } catch (e) {
    // 404: the task has not reached the server yet; anything else: offline.
    offline.value = !(e instanceof ApiError && e.status === 404)
  }
}

onMounted(async () => {
  events.value = (await db.history.get(props.taskId))?.events ?? []
  await load()
})

// Refresh once local changes reach the server.
watch(
  () => props.pending,
  (pending, was) => {
    if (was && !pending) void load()
  },
)
</script>

<template>
  <section>
    <h3 class="mb-2 text-sm font-medium text-gray-600 dark:text-gray-400">History</h3>
    <p v-if="pending" class="mb-2 text-xs text-amber-700 dark:text-amber-300">Local changes not synced yet.</p>
    <p v-if="offline && !events.length" class="text-xs text-gray-500">History is not available offline.</p>
    <ol class="space-y-1.5 text-sm">
      <li v-for="e in [...events].reverse()" :key="e.id" class="flex flex-wrap items-baseline gap-x-2">
        <span>{{ describeEvent(e) }}</span>
        <span class="text-xs text-gray-500">{{ e.actor_name }} · {{ relativeTime(e.occurred_at) }}</span>
        <span class="chip bg-gray-100 text-gray-600 dark:bg-gray-800 dark:text-gray-300">{{ viaLabel[e.via] }}</span>
      </li>
    </ol>
  </section>
</template>
