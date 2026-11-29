<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { db } from '../db'
import { renderMarkdown } from '../lib/markdown'
import { deleteTask, updateTask, type TaskChange } from '../tasks/local'
import { scheduleSync } from '../sync'
import type { Task } from '../types'
import TaskHistory from './TaskHistory.vue'

const props = defineProps<{ task: Task; meId: string; pending: boolean }>()
const emit = defineEmits<{ close: [] }>()

const isOwner = computed(() => props.task.owner_id === props.meId)
const form = reactive({
  title: props.task.title,
  priority: props.task.priority ?? '',
  due_date: props.task.due_date ?? '',
  start_date: props.task.start_date ?? '',
  projects: props.task.projects.join(' '),
  contexts: props.task.contexts.filter((c) => c.toLowerCase() !== 'private').join(' '),
  private: props.task.is_private,
})
const description = ref(props.task.description ?? '')
// Show existing notes rendered; start typing straight away otherwise.
const preview = ref(description.value !== '')
const rendered = computed(() => renderMarkdown(description.value))
const asText = ref(false)
const text = ref(props.task.text)
const error = ref('')

const words = (s: string) => s.split(/[\s,]+/).map((w) => w.replace(/^[+@]/, '')).filter(Boolean)

async function save() {
  error.value = ''
  if (props.task.is_private && !form.private && !confirm('Share this task with everyone in the household?')) return
  const change: TaskChange = asText.value
    ? { text: text.value, description: description.value }
    : {
        description: description.value,
        title: form.title,
        priority: form.priority || null,
        due_date: form.due_date || null,
        start_date: form.start_date || null,
        projects: words(form.projects),
        contexts: [...words(form.contexts), ...(form.private ? ['private'] : [])],
      }
  if (asText.value && !isOwner.value) {
    // Only the owner can change privacy: keep it as it was.
    const hasPrivate = /(^|\s)@private(\s|$)/i.test(text.value)
    if (hasPrivate !== props.task.is_private) {
      error.value = 'Only the owner can make this task private or shared.'
      return
    }
  }
  try {
    await updateTask(db, props.task.id, change)
    scheduleSync()
    emit('close')
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function remove() {
  if (!confirm('Delete this task?')) return
  await deleteTask(db, props.task.id)
  scheduleSync()
  emit('close')
}
</script>

<template>
  <div class="fixed inset-0 z-10 flex items-end justify-center bg-black/40 sm:items-center" @click.self="emit('close')">
    <div class="max-h-[90vh] w-full max-w-lg overflow-y-auto rounded-t-xl bg-white p-4 shadow-xl sm:rounded-xl dark:bg-gray-900">
      <form class="space-y-3" @submit.prevent="save">
        <div class="flex items-center justify-between">
          <h2 class="font-semibold">Edit task</h2>
          <button type="button" class="text-sm text-blue-600" @click="asText = !asText">
            {{ asText ? 'Edit fields' : 'Edit as todo.txt' }}
          </button>
        </div>

        <textarea v-if="asText" v-model="text" rows="3" class="input font-mono text-sm" />
        <template v-else>
          <input v-model="form.title" class="input" aria-label="Title" required />
          <div class="grid grid-cols-2 gap-3">
            <label class="text-sm">Due<input v-model="form.due_date" type="date" class="input mt-1" /></label>
            <label class="text-sm">Start<input v-model="form.start_date" type="date" class="input mt-1" /></label>
            <label class="text-sm">Projects<input v-model="form.projects" class="input mt-1" placeholder="Home Garden" /></label>
            <label class="text-sm">Contexts<input v-model="form.contexts" class="input mt-1" placeholder="phone shop" /></label>
            <label class="text-sm">
              Priority
              <select v-model="form.priority" class="input mt-1">
                <option value="">None</option>
                <option v-for="p in 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'" :key="p" :value="p">{{ p }}</option>
              </select>
            </label>
            <label class="flex items-center gap-2 self-end pb-2 text-sm" :class="{ 'opacity-50': !isOwner }" :title="isOwner ? '' : 'Only the owner can change this'">
              <input v-model="form.private" type="checkbox" :disabled="!isOwner" class="h-4 w-4 accent-blue-600" />
              Private (only me)
            </label>
          </div>
        </template>

        <section class="text-sm">
          <div class="mb-1 flex items-center justify-between">
            <span>Description <span class="text-xs text-gray-500">(Markdown)</span></span>
            <div class="flex gap-1 text-xs" role="tablist">
              <button type="button" role="tab" :aria-selected="!preview" class="rounded px-2 py-0.5" :class="!preview ? 'bg-gray-200 dark:bg-gray-700' : 'text-gray-500'" @click="preview = false">Write</button>
              <button type="button" role="tab" :aria-selected="preview" class="rounded px-2 py-0.5" :class="preview ? 'bg-gray-200 dark:bg-gray-700' : 'text-gray-500'" @click="preview = true">Preview</button>
            </div>
          </div>
          <template v-if="preview">
            <!-- eslint-disable-next-line vue/no-v-html -- sanitised by renderMarkdown -->
            <div v-if="description.trim()" class="markdown input min-h-16 cursor-text" @dblclick="preview = false" v-html="rendered" />
            <button v-else type="button" class="input min-h-16 text-left text-gray-400" @click="preview = false">No description. Click to add one.</button>
          </template>
          <textarea
            v-else
            v-model="description"
            rows="6"
            class="input font-mono text-sm"
            aria-label="Description"
            placeholder="Details, links, checklists… e.g. - [ ] call **Bob**"
          />
        </section>

        <p v-if="error" class="text-sm text-red-600">{{ error }}</p>
        <div class="flex justify-between gap-2">
          <button type="button" class="btn text-red-600" @click="remove">Delete</button>
          <div class="flex gap-2">
            <button type="button" class="btn" @click="emit('close')">Cancel</button>
            <button type="submit" class="btn-primary">Save</button>
          </div>
        </div>
      </form>
      <hr class="my-4 border-gray-200 dark:border-gray-800" />
      <TaskHistory :task-id="task.id" :pending="pending" />
    </div>
  </div>
</template>
