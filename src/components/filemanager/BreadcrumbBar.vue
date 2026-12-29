<script setup>
import { ArrowLeft,ArrowRight,ArrowUp,Folder } from '@lucide/vue'
import {useI18n} from '@/composables/useI18n'
const {t}=useI18n()
import { ref, watch } from 'vue'

const props = defineProps({
  currentDir: { type: String, required: true },
  canGoBack: Boolean,
  canGoForward: Boolean,
})
const emit = defineEmits(['navigate', 'back', 'forward'])

const pathInput = ref(props.currentDir)

watch(() => props.currentDir, (v) => { pathInput.value = v })

function onEnter() {
  let p = pathInput.value.trim()
  if (!p) return
  if (!p.startsWith('/')) p = '/' + p
  // Normalize double slashes
  p = p.replace(/\/+/g, '/')
  emit('navigate', p)
}

function onFocus() {
  pathInput.value = props.currentDir
}
</script>

<template>
  <div class="flex gap-1 items-center px-4 pb-3 border-b border-[var(--color-divider)]">
    <button class="icon-btn" :title="t('ui.back')" @click="emit('back')" :disabled="!canGoBack"><ArrowLeft/></button>
    <button class="icon-btn" :title="t('ui.forward')" @click="emit('forward')" :disabled="!canGoForward"><ArrowRight/></button>
    <button class="icon-btn" :title="t('ui.up')" :disabled="currentDir==='/'" @click="emit('navigate',currentDir.split('/').slice(0,-1).join('/')||'/')"><ArrowUp/></button>
    <div class="field flex-1 font-mono"><Folder/><input :aria-label="t('ui.path')" spellcheck="false" v-model="pathInput" @focus="onFocus" @keydown.enter="onEnter" @keydown.esc="onFocus"></div>
  </div>
</template>
