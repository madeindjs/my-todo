import { liveQuery } from 'dexie'
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { db } from '../db'
import { tagCounts } from '../tasks/lists'
import type { Task } from '../types'

export const useTasks = defineStore('tasks', () => {
  const all = ref<Task[]>([])
  const loaded = ref(false)
  liveQuery(() => db.tasks.toArray()).subscribe({
    next: (tasks) => {
      all.value = tasks
      loaded.value = true
    },
    error: (e) => console.error('tasks query failed', e),
  })
  const projects = computed(() => tagCounts(all.value, 'projects'))
  const contexts = computed(() => tagCounts(all.value, 'contexts'))
  return { all, loaded, projects, contexts }
})
