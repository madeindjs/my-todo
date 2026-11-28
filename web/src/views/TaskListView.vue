<script setup lang="ts">
import { liveQuery } from 'dexie'
import { computed, onBeforeUnmount, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import FilterNav from '../components/FilterNav.vue'
import Icon from '../components/Icon.vue'
import QuickAdd from '../components/QuickAdd.vue'
import SyncIndicator from '../components/SyncIndicator.vue'
import TaskEditor from '../components/TaskEditor.vue'
import TaskItem from '../components/TaskItem.vue'
import { db } from '../db'
import { useAuth } from '../stores/auth'
import { useTasks } from '../stores/tasks'
import { scheduleSync } from '../sync'
import { filterTasks, type ListName, type ListQuery } from '../tasks/lists'
import { createTask, setDone } from '../tasks/local'

const auth = useAuth()
const store = useTasks()
const route = useRoute()
const router = useRouter()

const query = computed<ListQuery>(() => ({
  list: (route.query.list as ListName) || 'today',
  project: (route.query.project as string) || undefined,
  context: (route.query.context as string) || undefined,
}))
const visible = computed(() => filterTasks(store.all, query.value))
const title = computed(() => {
  const q = query.value
  if (q.project) return `+${q.project}`
  if (q.context) return `@${q.context}`
  return { today: 'Today', upcoming: 'Upcoming', all: 'All tasks', private: 'Private', done: 'Done' }[q.list]
})
const preset = computed(() => {
  const q = query.value
  if (q.project) return `+${q.project}`
  if (q.context) return `@${q.context}`
  return q.list === 'private' ? '@private' : ''
})

const pendingIds = ref(new Set<string>())
const sub = liveQuery(() => db.outbox.toCollection().primaryKeys()).subscribe((keys) => {
  pendingIds.value = new Set(keys as string[])
})
onBeforeUnmount(() => sub.unsubscribe())

const editing = computed(() => store.all.find((t) => t.id === route.query.task) ?? null)
const error = ref('')

function select(q: ListQuery) {
  void router.replace({ query: { list: q.list, project: q.project, context: q.context } })
}
function open(id: string) {
  void router.push({ query: { ...route.query, task: id } })
}
function closeEditor() {
  const { task: _, ...rest } = route.query
  void router.replace({ query: rest })
}

async function add(text: string) {
  error.value = ''
  try {
    await createTask(db, auth.me!, text)
    scheduleSync()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function toggle(id: string, done: boolean) {
  await setDone(db, id, done)
  scheduleSync()
}
</script>

<template>
  <main class="mx-auto max-w-2xl px-4 pb-16 pt-3" style="padding-top: max(0.75rem, env(safe-area-inset-top))">
    <header class="mb-3 flex items-center justify-between">
      <h1 class="text-xl font-semibold">{{ title }}</h1>
      <div class="flex items-center gap-1">
        <SyncIndicator />
        <RouterLink to="/settings" class="btn border-transparent" aria-label="Settings"><Icon name="settings" /></RouterLink>
      </div>
    </header>

    <FilterNav :query="query" :projects="store.projects" :contexts="store.contexts" @select="select" />

    <div class="my-3">
      <QuickAdd
        :projects="store.projects.map((p) => p.name)"
        :contexts="store.contexts.map((c) => c.name)"
        :preset="preset"
        @add="add"
      />
      <p v-if="error" class="mt-1 text-sm text-red-600">{{ error }}</p>
    </div>

    <ul v-if="visible.length">
      <TaskItem
        v-for="t in visible"
        :key="t.id"
        :task="t"
        @toggle="toggle(t.id, !t.done)"
        @open="open(t.id)"
      />
    </ul>
    <p v-else-if="store.loaded" class="py-10 text-center text-sm text-gray-500">Nothing here.</p>

    <TaskEditor
      v-if="editing && auth.me"
      :key="editing.id"
      :task="editing"
      :me-id="auth.me.id"
      :pending="pendingIds.has(editing.id)"
      @close="closeEditor"
    />
  </main>
</template>
