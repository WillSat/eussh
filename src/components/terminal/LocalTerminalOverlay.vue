<script setup>
import { ref, toRef, watch, onMounted, onBeforeUnmount, computed } from 'vue'
import { useXterm } from '@/composables/useXterm'
import { invoke } from '@/utils/ipc'
import { useToast } from '@/composables/useToast'
import { useI18n } from '@/composables/useI18n'
import { getTerminalTheme } from '@/utils/theme'
import { useSettingsStore } from '@/stores/useSettingsStore'

const { t } = useI18n()
const settings = useSettingsStore()
const props = defineProps({
  visible: { type: Boolean, default: true },
})
const emit = defineEmits(['close'])

const terminalBg = computed(() => getTerminalTheme(settings.terminalColorPreset).background)

const sessionIdRef = ref('')
defineExpose({ sessionId: sessionIdRef })
const { term, containerRef, init, destroy, refitAndFocus } = useXterm(sessionIdRef, {
  writeCmd: 'local_terminal_write',
  resizeCmd: 'local_terminal_resize',
  isActive: toRef(props, 'visible'),
})


let disposed = false
function kill(sessionId) {
  if (sessionId) invoke('local_terminal_kill', { sessionId }).catch(() => {})
}

function handleClose() {
  emit('close')
}

watch(() => props.visible, async (v) => {
  if (v) await refitAndFocus()
})

onMounted(async () => {

  await init()
  if (disposed) return

  const cols = term.value?.cols || 80
  const rows = term.value?.rows || 24

  try {
    const id = await invoke('local_terminal_spawn', { cols, rows })
    if (disposed) kill(id)
    else sessionIdRef.value = id
  } catch (e) {
    destroy()
    if (!disposed) {
      useToast().error(String(e))
      handleClose()
    }
  }
})

onBeforeUnmount(() => {
  disposed = true
  kill(sessionIdRef.value)
})
</script>
<template>
  <div v-show="visible" class="absolute inset-0 z-50 bg-[var(--color-bg-primary)] flex flex-col">
    <div class="shrink-0 flex items-center justify-between px-4 h-10 bg-[var(--color-bg-secondary)] border-b border-[var(--color-bg-tertiary)]/30 select-none">
      <div class="flex items-center gap-2">
        <span class="text-[12px] font-semibold text-[var(--color-text-primary)]">localhost</span>
      </div>
      <button :title="t('ui.close')" @click="handleClose"
        class="w-7 h-7 flex items-center justify-center rounded-md text-[var(--color-text-tertiary)] hover:text-[var(--color-text-primary)] hover:bg-[var(--color-bg-tertiary)] transition-colors">
        <svg class="w-4 h-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
      </button>
    </div>
    <div ref="containerRef" class="flex-1 min-h-0 p-3" :style="{ backgroundColor: terminalBg }" />
  </div>
</template>
