<script setup lang="ts">
import type { ListName, ListQuery } from '../tasks/lists'

defineProps<{
  query: ListQuery
  projects: { name: string; count: number }[]
  contexts: { name: string; count: number }[]
}>()
const emit = defineEmits<{ select: [q: ListQuery] }>()

const lists: { name: ListName; label: string }[] = [
  { name: 'today', label: 'Today' },
  { name: 'upcoming', label: 'Upcoming' },
  { name: 'all', label: 'All' },
  { name: 'private', label: 'Private' },
  { name: 'done', label: 'Done' },
]
const active = 'bg-blue-600 text-white border-blue-600 hover:bg-blue-700 dark:hover:bg-blue-700'
</script>

<template>
  <nav class="space-y-2">
    <div class="flex gap-1 overflow-x-auto pb-1">
      <button
        v-for="l in lists"
        :key="l.name"
        type="button"
        class="btn shrink-0"
        :class="{ [active]: query.list === l.name && !query.project && !query.context }"
        @click="emit('select', { list: l.name })"
      >
        {{ l.label }}
      </button>
    </div>
    <div v-if="projects.length || contexts.length" class="flex gap-1 overflow-x-auto pb-1">
      <button
        v-for="p in projects"
        :key="'p' + p.name"
        type="button"
        class="btn shrink-0 text-xs"
        :class="{ [active]: query.project?.toLowerCase() === p.name.toLowerCase() }"
        @click="emit('select', { list: 'all', project: p.name })"
      >
        +{{ p.name }} <span class="opacity-60">{{ p.count }}</span>
      </button>
      <button
        v-for="c in contexts"
        :key="'c' + c.name"
        type="button"
        class="btn shrink-0 text-xs"
        :class="{ [active]: query.context?.toLowerCase() === c.name.toLowerCase() }"
        @click="emit('select', { list: 'all', context: c.name })"
      >
        @{{ c.name }} <span class="opacity-60">{{ c.count }}</span>
      </button>
    </div>
  </nav>
</template>
