<script setup>
import {Folder, FileText} from '@lucide/vue'
const props = defineProps({
  files: Array,
  selections: Array,
})
const emit = defineEmits(['select', 'doubleClick', 'contextMenu'])

function isSelected(name) {
  return (props.selections || []).includes(name)
}
</script>

<template>
  <div class="grid p-3 gap-3" style="grid-template-columns: repeat(auto-fill, minmax(90px, 1fr));">
    <div v-for="f in files" :key="f.name"
      :class="[
        'flex flex-col items-center p-2 rounded-lg cursor-pointer select-none transition-colors',
        isSelected(f.name) ? 'bg-accent-dim' : 'hover:bg-[var(--color-bg-tertiary)]',
      ]"
      @click.stop="emit('select', f, $event)"
      tabindex="0" @keydown.enter.prevent="emit('doubleClick', f)" @dblclick="emit('doubleClick', f)"
      @contextmenu.prevent.stop="emit('contextMenu', f, $event)">
      <component :is="f.is_dir?Folder:FileText" style="width:36px;height:36px" :style="{color:f.is_dir?'var(--ink-accent)':'var(--color-text-tertiary)',fill:f.is_dir?'var(--tint)':'none'}"/>
      <span class="text-[11px] text-center break-all w-full line-clamp-2"
        :class="f.name.startsWith('.') ? 'text-[var(--color-text-tertiary)]' : 'text-[var(--color-text-primary)]'"
      >{{ f.name }}</span>
    </div>
  </div>
</template>
