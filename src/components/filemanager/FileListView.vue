<script setup>
import {Folder, FileText} from '@lucide/vue'
import { useI18n } from '@/composables/useI18n'
const { t } = useI18n()

const props = defineProps({
  files: Array,
  selections: Array,
})
const emit = defineEmits(['select', 'doubleClick', 'contextMenu'])

function isSelected(name) {
  return (props.selections || []).includes(name)
}

function formatSize(bytes) {
  if (!bytes) return '--'
  if (bytes < 1024) return bytes + ' B'
  if (bytes < 1048576) return (bytes / 1024).toFixed(1) + ' KB'
  if (bytes < 1073741824) return (bytes / 1048576).toFixed(1) + ' MB'
  return (bytes / 1073741824).toFixed(2) + ' GB'
}

function formatDate(ts) {
  if (!ts || ts === 0) return '--'
  try {
    const d = new Date(ts * 1000)
    if (isNaN(d.getTime())) return '--'
    return d.toLocaleDateString([], { year: 'numeric', month: 'short', day: 'numeric' })
      + ' ' + d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  } catch { return '--' }
}

function formatPerms(p) {
  if (!p) return '--'
  // If already in symbolic form like drwxr-xr-x, return as-is
  if (p.length >= 9 && p.match(/^[d\-l]/)) return p
  // If octal like 0755 or 755, return as-is
  return p
}

function rowClass(name) {
  return isSelected(name)
    ? 'bg-accent-dim hover-bg-accent-dim'
    : 'hover:bg-[var(--color-bg-tertiary)]'
}
</script>

<template>
  <table class="w-full text-sm select-none">
    <thead>
      <tr class="bg-[var(--color-bg-tertiary)] text-[11px] text-[var(--color-text-tertiary)] uppercase tracking-wider">
        <th class="text-left py-1.5 px-3 font-medium">{{ t('filemanager.name') }}</th>
        <th class="text-left py-1.5 px-2 font-medium w-24 hidden lg:table-cell">{{ t('filemanager.perms') }}</th>
        <th class="text-left py-1.5 px-2 font-medium w-24 hidden md:table-cell">{{ t('filemanager.owner') }}</th>
        <th class="text-left py-1.5 px-2 font-medium w-20 hidden md:table-cell">{{ t('filemanager.group') }}</th>
        <th class="text-right py-1.5 px-3 font-medium w-24">{{ t('filemanager.size') }}</th>
        <th class="text-right py-1.5 px-3 font-medium w-40">{{ t('filemanager.modified') }}</th>
      </tr>
    </thead>
    <tbody>
      <tr v-for="f in files" :key="f.name"
        :class="['cursor-pointer select-none transition-colors', rowClass(f.name)]"
        @click.stop="emit('select', f, $event)"
        tabindex="0" @keydown.enter.prevent="emit('doubleClick', f)" @dblclick="emit('doubleClick', f)"
        @contextmenu.prevent.stop="emit('contextMenu', f, $event)">
        <td class="py-1 px-3 flex items-center gap-2">
          <component :is="f.is_dir?Folder:FileText" style="width:18px;height:18px" :style="{color:f.is_dir?'var(--ink-accent)':'var(--color-text-tertiary)',fill:f.is_dir?'var(--tint)':'none'}"/>
          <span class="truncate" :class="f.name.startsWith('.') ? 'opacity-70' : ''">{{ f.name }}</span>
        </td>
        <td class="py-1 px-2 text-xs text-[var(--color-text-tertiary)] font-mono hidden lg:table-cell">{{ formatPerms(f.perms) }}</td>
        <td class="py-1 px-2 text-xs text-[var(--color-text-tertiary)] truncate max-w-0 hidden md:table-cell">{{ f.owner || '--' }}</td>
        <td class="py-1 px-2 text-xs text-[var(--color-text-tertiary)] truncate max-w-0 hidden md:table-cell">{{ f.group || '--' }}</td>
        <td class="py-1 px-3 text-right text-xs text-[var(--color-text-tertiary)] tabular-nums">{{ f.is_dir ? '--' : formatSize(f.size) }}</td>
        <td class="py-1 px-3 text-right text-xs text-[var(--color-text-tertiary)]">{{ formatDate(f.modified) }}</td>
      </tr>
    </tbody>
  </table>
</template>
