<script setup>
import { computed, watch, ref } from 'vue'
import { LayoutDashboard, Terminal, Folder, X, SquareTerminal, FolderPlus } from '@lucide/vue'
import { useServerStore } from '@/stores/useServerStore'
import { useI18n } from '@/composables/useI18n'
const { t } = useI18n()
const store = useServerStore()
const server = computed(() => store.activeServer)
const tabs = ref()
const types = {overview:[LayoutDashboard,'ui.overview'],terminal:[Terminal,'ui.terminal'],filemanager:[Folder,'overview.fileManager']}
watch(() => server.value?.activeTabId, () => tabs.value?.querySelector('.current')?.scrollIntoView({block:'nearest',inline:'nearest'}),{flush:'post'})
</script>
<template>
  <div v-if="server" class="bar">
    <div ref="tabs" class="tabs">
      <div v-for="tab in server.tabs" :key="tab.id" :class="{current:server.activeTabId===tab.id}" class="tab">
        <button @click="store.setActiveTab(server.id,tab.id)"><component :is="types[tab.type][0]"/>{{t(types[tab.type][1])}} {{tab.title.match(/\d+$/)?.[0]}}</button>
        <button v-if="tab.type!=='overview'" class="icon-btn" :title="t('ui.close')" @click="store.removeTab(server.id,tab.id)"><X/></button>
      </div>
    </div>
    <button class="icon-btn ml-auto" :title="t('tabbar.newTerminal')" @click="store.addTerminalTab(server.id)"><SquareTerminal/></button>
    <button class="icon-btn" :title="t('tabbar.newFileManager')" @click="store.addFileManagerTab(server.id)"><FolderPlus/></button>
  </div>
</template>
<style scoped>
.bar,.tabs,.tab,.tab button{display:flex;align-items:center;flex:none}
.bar{height:41px;padding:0 12px;gap:3px;background:var(--color-bg-secondary);border-bottom:1px solid var(--color-divider)}
.tabs{min-width:0;overflow:auto;flex:initial;scrollbar-width:none}
.tab{height:40px;padding:0 10px;border-bottom:2px solid transparent;color:var(--color-text-secondary);gap:5px}
.tab button{gap:7px;height:100%;font-size:12px}
.tab svg{width:15px}
.tab .icon-btn{width:21px;height:21px}
.current{color:var(--ink-accent);border-color:var(--color-accent);font-weight:600;background:var(--color-bg-primary)}
</style>
