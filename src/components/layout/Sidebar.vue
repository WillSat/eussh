<script setup>
import { version } from '@/../package.json'
import { ref } from 'vue'
import { House, SquareTerminal, Layers, Settings2, PanelLeftClose } from '@lucide/vue'
import { useSettingsStore } from '@/stores/useSettingsStore'
import { useI18n } from '@/composables/useI18n'
import ServersView from './sidebar/ServersView.vue'
const { t } = useI18n()
const settings = useSettingsStore()
defineProps({ view:String })
defineEmits(['navigate','toggle','edit','connect'])
const list = ref()
defineExpose({ search: () => list.value.search() })
const items = [['home',House,'ui.home'],['terminal',SquareTerminal,'activity.terminal'],['batch',Layers,'activity.batch']]
function resize(event) {
  if (event.currentTarget.hasPointerCapture(event.pointerId)) settings.sidebarWidth = Math.min(400, Math.max(216,event.clientX))
}
</script>
<template>
  <aside :style="{width:settings.sidebarWidth+'px'}">
    <header><span class="brand"><SquareTerminal /></span>Eussh
      <button class="icon-btn ml-auto" :title="t('ui.sidebar')" @click="$emit('toggle')"><PanelLeftClose/></button>
    </header>
    <nav>
      <button v-for="[id,icon,label] in items" :key="id" class="nav-btn" :class="{chosen:view===id}" @click="$emit('navigate',id)">
        <component :is="icon"/>{{ t(label) }}
      </button>
    </nav>
    <ServersView ref="list" :active="view==='server'" @edit="$emit('edit',$event)" @connect="$emit('connect',$event)" />
    <button class="nav-btn" :class="{chosen:view==='settings'}" @click="$emit('navigate','settings')"><Settings2/>{{ t('activity.settings') }}<span class="subtle ml-auto">v{{ version }}</span></button>
    <div class="resize" @pointerdown.prevent="$event.currentTarget.setPointerCapture($event.pointerId)" @pointermove="resize" @lostpointercapture="settings.save()" @dblclick="settings.sidebarWidth=260;settings.save()" />
  </aside>
</template>
<style scoped>
aside{display:flex;flex-direction:column;position:relative;flex:none;min-width:216px;max-width:min(400px,32vw);padding:0 13px 12px;background:var(--color-bg-sidebar);border-right:1px solid var(--color-divider);user-select:none}
header{display:flex;align-items:center;gap:10px;height:66px;padding:0 4px 0 8px;font-size:20px;font-weight:700;letter-spacing:-.6px;flex:none}
.brand{display:grid;place-items:center;width:30px;height:30px;background:linear-gradient(145deg,#599bff,#1856da);border-radius:9px;color:white;box-shadow:0 2px 5px #2861ce30}
.brand svg{width:22px;height:22px}
nav{display:grid;gap:3px;padding:5px 0 18px;border-bottom:1px solid var(--color-divider)}
.resize{position:absolute;right:-3px;inset-block:0;width:6px;cursor:col-resize;z-index:3;touch-action:none}
.resize:hover{background:var(--tint)}
</style>
