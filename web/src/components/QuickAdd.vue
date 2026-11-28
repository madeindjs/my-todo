<script setup lang="ts">
import { computed, ref } from 'vue'
import { parse } from '../lib/todotxt'

const props = defineProps<{ projects: string[]; contexts: string[]; preset: string }>()
const emit = defineEmits<{ add: [text: string] }>()

const text = ref('')
const error = ref('')
const input = ref<HTMLInputElement>()

const parsed = computed(() => parse(text.value))
const currentWord = computed(() => text.value.split(/\s/).pop() ?? '')
const suggestions = computed(() => {
  const w = currentWord.value
  if (w.length < 1 || !(w.startsWith('+') || w.startsWith('@'))) return []
  const pool = w.startsWith('+') ? props.projects : [...props.contexts, 'private']
  const prefix = w.slice(1).toLowerCase()
  return [...new Set(pool)]
    .filter((name) => name.toLowerCase().startsWith(prefix) && name.toLowerCase() !== prefix)
    .slice(0, 6)
    .map((name) => w[0] + name)
})

function complete(s: string) {
  text.value = text.value.slice(0, text.value.length - currentWord.value.length) + s + ' '
  input.value?.focus()
}

function submit() {
  error.value = ''
  let line = text.value.trim()
  if (!line) return
  if (props.preset && !line.toLowerCase().split(/\s+/).includes(props.preset.toLowerCase())) line += ` ${props.preset}`
  if (!parse(line).title) {
    error.value = 'Add a title, e.g. "Call mom @phone due:2026-12-01"'
    return
  }
  emit('add', line)
  text.value = ''
}
</script>

<template>
  <form class="relative" @submit.prevent="submit">
    <input
      ref="input"
      v-model="text"
      class="input"
      placeholder="Add a task: Buy milk +Groceries @shop due:2026-12-01"
      autocapitalize="sentences"
      enterkeyhint="done"
    />
    <div v-if="suggestions.length" class="mt-1 flex flex-wrap gap-1">
      <button v-for="s in suggestions" :key="s" type="button" class="btn py-0.5 text-xs" @click="complete(s)">{{ s }}</button>
    </div>
    <p v-if="text.trim() && (parsed.projects.length || parsed.contexts.length || parsed.due_date || parsed.start_date)" class="mt-1 flex flex-wrap gap-1 text-xs text-gray-500">
      <span v-for="p in parsed.projects" :key="'p' + p">+{{ p }}</span>
      <span v-for="c in parsed.contexts" :key="'c' + c">@{{ c }}</span>
      <span v-if="parsed.due_date">· due {{ parsed.due_date }}</span>
      <span v-if="parsed.start_date">· starts {{ parsed.start_date }}</span>
    </p>
    <p v-if="error" class="mt-1 text-sm text-red-600">{{ error }}</p>
  </form>
</template>
