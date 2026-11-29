<script setup lang="ts">
import { computed } from 'vue'
import { dueStatus } from '../tasks/lists'
import type { Task } from '../types'
import Icon from './Icon.vue'

const props = defineProps<{ task: Task }>()
const emit = defineEmits<{ toggle: []; open: [] }>()

const due = computed(() => dueStatus(props.task))
const dueClass = computed(
  () =>
    ({
      overdue: 'bg-red-100 text-red-800 dark:bg-red-900 dark:text-red-100',
      today: 'bg-amber-100 text-amber-900 dark:bg-amber-900 dark:text-amber-100',
      later: 'bg-gray-100 text-gray-700 dark:bg-gray-800 dark:text-gray-300',
    })[due.value ?? 'later'],
)
const contexts = computed(() => props.task.contexts.filter((c) => c.toLowerCase() !== 'private'))
</script>

<template>
  <li class="flex items-start gap-3 border-b border-gray-100 py-2.5 dark:border-gray-800">
    <input
      type="checkbox"
      :checked="task.done"
      :aria-label="task.done ? 'Mark as not done' : 'Mark as done'"
      class="mt-1 h-5 w-5 shrink-0 accent-blue-600"
      @change="emit('toggle')"
    />
    <button type="button" class="min-w-0 flex-1 text-left" @click="emit('open')">
      <span class="block" :class="{ 'text-gray-400 line-through': task.done }">
        <span v-if="task.priority" class="mr-1 font-semibold text-blue-600">({{ task.priority }})</span>{{ task.title }}
      </span>
      <span class="mt-1 flex flex-wrap items-center gap-1">
        <Icon v-if="task.is_private" name="lock" class="text-gray-500" />
        <span v-if="task.description" title="Has a description"><Icon name="note" class="text-gray-500" /></span>
        <span v-for="p in task.projects" :key="p" class="chip bg-blue-50 text-blue-800 dark:bg-blue-950 dark:text-blue-200">+{{ p }}</span>
        <span v-for="c in contexts" :key="c" class="chip bg-green-50 text-green-800 dark:bg-green-950 dark:text-green-200">@{{ c }}</span>
        <span v-if="task.due_date" class="chip" :class="dueClass">due {{ task.due_date }}</span>
        <span v-if="task.start_date && !task.done" class="chip text-gray-500">starts {{ task.start_date }}</span>
      </span>
    </button>
  </li>
</template>
