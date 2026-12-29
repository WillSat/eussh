<script setup>
import { computed } from 'vue'
import { Plus, Terminal, Search, Layers, Settings2, Server, ArrowUpRight, SquareTerminal } from '@lucide/vue'
import { useI18n } from '@/composables/useI18n'
import { useConnectionStore } from '@/stores/useConnectionStore'
import { useServerStore } from '@/stores/useServerStore'
import Summit from './Summit.vue'
const { t } = useI18n()
const store = useConnectionStore()
const servers = useServerStore()
defineEmits(['connect','navigate'])
const recent = computed(() => {
  const used=store.profiles.filter(p=>p.last_connected)
  return used.length ? used.sort((a,b)=>b.last_connected-a.last_connected).slice(0,4) : store.profiles.slice(0,4)
})
const actions = [['search',Search,'ui.find','searchDesc','K'],['terminal',SquareTerminal,'activity.terminal','shellDesc','J'],['batch',Layers,'activity.batch','batchDesc','E'],['settings',Settings2,'settings.title','settingsDesc',',']]
const mod = /Mac/.test(navigator.platform)?'⌘':'Ctrl'
</script>
<template>
  <div class="h-full overflow-y-auto">
    <div class="page start">
      <section class="scene">
        <Summit/>
        <div class="relative">
          <h1>{{ t('ui.heading') }}</h1>
          <p>{{t('ui.intro')}}</p>
          <div class="flex flex-wrap gap-2">
            <button class="btn primary" @click="$emit('navigate','new')"><Plus/>{{t('connection.newTitle')}}</button>
            <button class="btn" @click="$emit('navigate','terminal')"><Terminal/>{{t('activity.terminal')}}</button>
          </div>
        </div>
      </section>
      <template v-if="recent.length">
        <h3>{{t(recent[0].last_connected?'ui.recent':'sidebar.connections')}}</h3>
        <div class="recent">
          <button class="surface" v-for="p in recent" :key="p.id" @click="$emit('connect',p)">
            <Server/><div class="min-w-0"><b class="block truncate">{{p.name}}</b><small class="block truncate">{{p.username}}@{{p.host}}</small></div>
            <i v-if="servers.servers.some(s=>s.id===p.id && s.tabs[0].status==='connected')"/><ArrowUpRight v-else class="ml-auto"/>
          </button>
        </div>
      </template>
      <h3>{{t('ui.actions')}}</h3>
      <div class="surface actions">
        <button v-for="[id,icon,label,desc,key] in actions" :key="id" @click="$emit('navigate',id)">
          <span :class="id"><component :is="icon"/></span>
          <b>{{t(label)}}</b><small>{{t('ui.'+desc)}}</small><kbd>{{mod}} {{key}}</kbd>
        </button>
      </div>
    </div>
  </div>
</template>
<style scoped>
.start{container-type:inline-size}
.scene{background:#e8f2ff;border-radius:17px;overflow:hidden;position:relative;display:flex;align-items:center;min-height:clamp(202px,28cqw,272px);padding:30px 4.5%;color:#102950}
html.dark .scene{background:#1d304d;color:#f3f7ff}
h1{font-weight:680;font-size:clamp(23px,3.6cqw,34px);letter-spacing:-.04em}
.scene p{margin:6px 0 23px;opacity:.8;font-size:13px;max-width:315px}
h3{margin:27px 0 13px}
.actions button,.recent button{display:flex;align-items:center;gap:13px;width:100%;text-align:left;min-width:0;padding:14px 18px}
.actions button+button{border-top:1px solid var(--color-divider)}
.actions button:hover,.recent button:hover{background:var(--color-bg-secondary)}
.actions span{display:grid;place-items:center;width:34px;height:34px;border-radius:10px;color:var(--ink-accent);background:var(--tint)}
.actions .terminal{color:#259884;background:#21b19719}.actions .batch{color:#9361e6;background:#9862eb1a}.actions .settings{color:var(--color-text-secondary);background:var(--color-bg-tertiary)}
.actions b{width:125px}b{font-weight:550}
small{font-size:12px;color:var(--color-text-tertiary)}
kbd{margin-left:auto;min-width:38px;text-align:center;font-size:12px;line-height:22px;background:var(--color-bg-secondary)}
.recent{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px}
.recent svg{color:var(--color-text-tertiary)}
i{width:7px;height:7px;border-radius:50%;background:var(--color-success);margin-left:auto;flex:none}
@container (max-width:580px){.actions small{display:none}.scene>svg{width:115%;left:-15%;opacity:.85;mask-image:linear-gradient(90deg,transparent 32%,black 82%)}.scene p{max-width:230px}.recent button{padding:11px;gap:8px}.scene .btn{padding:0 9px;font-size:12px}}
</style>
