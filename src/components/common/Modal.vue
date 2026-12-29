<script setup>
import { ref,watch } from 'vue'
import { X } from '@lucide/vue'
import { useI18n } from '@/composables/useI18n'
const {t}=useI18n()
const props=defineProps({visible:Boolean,title:String})
const emit=defineEmits(['close'])
const panel=ref()
watch([panel,()=>props.visible],([el,visible])=>{
  if(!el)return
  if(visible)el.showModal()
  else el.close()
},{flush:'post'})
</script>
<template>
  <Teleport to="body">
    <dialog ref="panel" :aria-label="title" @cancel.prevent="emit('close')">
      <header><h2>{{title}}</h2><button class="icon-btn" :title="t('ui.close')" @click="emit('close')"><X/></button></header>
      <slot/>
    </dialog>
  </Teleport>
</template>
<style scoped>
dialog{margin:auto;width:min(470px,94vw);max-height:92vh;border-radius:16px;background:var(--color-bg-primary);color:var(--color-text-primary);box-shadow:0 20px 90px #07162f40;padding:0 24px 22px}
dialog::backdrop{background:#0d1c4052;backdrop-filter:blur(4px)}
header{display:flex;justify-content:space-between;align-items:center;padding:18px 0;position:sticky;top:0;background:inherit;z-index:1}
h2{overflow-wrap:anywhere;font-size:17px;font-weight:650}
</style>
