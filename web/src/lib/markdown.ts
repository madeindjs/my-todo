// Markdown → sanitised HTML for task descriptions (written by any household
// member or agent, so never trusted as raw HTML).

import DOMPurify from 'dompurify'
import { marked } from 'marked'

marked.setOptions({ gfm: true, breaks: true })

// Links open in a new tab, without giving it access to this window.
DOMPurify.addHook('afterSanitizeAttributes', (node) => {
  if (node.tagName === 'A' && node.hasAttribute('href')) {
    node.setAttribute('target', '_blank')
    node.setAttribute('rel', 'noopener noreferrer')
  }
})

export function renderMarkdown(src: string): string {
  return DOMPurify.sanitize(marked.parse(src, { async: false }), {
    // `input` stays for GFM task lists (rendered disabled).
    FORBID_TAGS: ['style', 'form', 'button', 'textarea', 'select'],
    ALLOW_UNKNOWN_PROTOCOLS: false,
  })
}
