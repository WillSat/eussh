<script setup>
import { computed, ref } from 'vue'
import { Search, Plus, Server, Pencil, Power, X } from '@lucide/vue'
import { useConnectionStore } from '@/stores/useConnectionStore'
import { useServerStore } from '@/stores/useServerStore'
import { useI18n } from '@/composables/useI18n'
const { t } = useI18n()
const connections = useConnectionStore()
const servers = useServerStore()
defineProps({active:Boolean})
const emit = defineEmits(['edit','connect'])
const mod = /Mac/.test(navigator.platform)?'⌘':'Ctrl'
const query = ref('')
const input = ref()
defineExpose({ search: () => { input.value.focus(); input.value.select() } })
const filtered = computed(() => connections.profiles.filter(p =>
  [p.name,p.host,p.username,p.group].some(v => v?.toLowerCase().includes(query.value.trim().toLowerCase()))))
const sessions = computed(() => new Map(servers.servers.map(s => [s.id, s.tabs[0].status])))
</script>
<template>
  <div class="section">{{ t('sidebar.connections') }} <span>{{ connections.profiles.length }}</span>
    <button class="icon-btn ml-auto" :title="t('connection.newTitle')" @click="emit('edit')"><Plus/></button>
  </div>
  <div class="field"><Search/><input ref="input" v-model="query" :placeholder="t('ui.search')" @keydown.esc="query=''" @keydown.enter.prevent="filtered.length && emit('connect',filtered[0])">
    <button v-if="query" @click="query=''"><X/></button><kbd v-else>{{mod}} K</kbd>
  </div>
  <div class="hosts">
    <div v-for="p in filtered" :key="p.id" class="host" :class="{ 'bg-accent-dim':active && servers.activeServerId===p.id }">
      <button class="open" :title="p.username+'@'+p.host+':'+p.port" @click="emit('connect',p)">
        <Server/><span class="min-w-0"><b class="block truncate">{{p.name || p.host}}</b><small class="block truncate">{{p.username}}@{{p.host}}</small></span>
        <i :class="sessions.get(p.id)" class="ml-auto"/>
      </button>
      <div class="tools">
        <button class="icon-btn" :title="t('sidebar.edit')" @click="emit('edit',p)"><Pencil/></button>
        <button v-if="sessions.has(p.id)" class="icon-btn" :title="t('sidebar.disconnect')" @click="servers.closeServer(p.id)"><Power/></button>
      </div>
    </div>
    <p v-if="!filtered.length" class="subtle text-center py-5">{{t(query?'ui.none':'sidebar.noConnections')}}</p>
    <button v-if="!connections.profiles.length" class="add" @click="emit('edit')"><Plus/>{{t('sidebar.addServer')}}</button>
  </div>
</template>
<style scoped>
.section{display:flex;align-items:center;gap:7px;font-size:11px;font-weight:600;text-transform:uppercase;letter-spacing:.06em;color:var(--color-text-secondary);padding:14px 0 8px 9px}
.section span{font-weight:500;color:var(--color-text-tertiary)}
.field svg,.tools svg{width:15px}
.hosts{overflow:auto;flex:1;min-height:0;margin:10px 0}
.host{display:flex;align-items:center;border-radius:9px;margin:2px 0;position:relative}
.host:hover:not(.bg-accent-dim){background:var(--color-bg-tertiary)}
.open,.add{display:flex;flex:1;min-width:0;text-align:left;align-items:center;gap:10px;padding:10px}
.open b{font-weight:550}.open small{font-size:11px;color:var(--color-text-tertiary)}
.open i{height:7px;width:7px;border-radius:50%;background:var(--color-text-tertiary);opacity:.4;flex:none}
.open .connected{background:var(--color-success);opacity:1}
.open :is(.connecting,.reconnecting){background:var(--color-warning);opacity:1}
.open :is(.error,.reconnect_failed){background:var(--color-danger);opacity:1}
.tools{display:flex;width:0;overflow:hidden;opacity:0}
.host:is(:hover,:focus-within) .tools{width:auto;opacity:1;padding-right:3px}
.host:is(:hover,:focus-within) i{display:none}
.tools button{width:25px}
.add{width:100%;border:1px dashed var(--color-text-tertiary);border-radius:8px;justify-content:center;color:var(--color-text-secondary);font-size:12px}
.add:hover{color:var(--ink-accent);background:var(--tint)}
</style>
