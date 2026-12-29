<script setup>
import { ref, computed, onMounted, onBeforeUnmount } from 'vue'
import { useServerStore } from '@/stores/useServerStore'
import { useSettingsStore } from '@/stores/useSettingsStore'
import { useI18n } from '@/composables/useI18n'
import { useLogger } from '@/composables/useLogger'
import { listen } from '@tauri-apps/api/event'

const props=defineProps({view:String})
const { t } = useI18n()
const serverStore = useServerStore()
const settingsStore = useSettingsStore()
const log = useLogger('StatusBar')

function toggleDebug() { log.togglePanel() }

const now = ref(new Date())
const progress = ref(null)
const completedMessage = ref(null)
let clockTimer = null

function fmtBytes(b) {
  if (b < 1024) return b + ' B'
  if (b < 1048576) return (b / 1024).toFixed(1) + ' KB'
  if (b < 1073741824) return (b / 1048576).toFixed(1) + ' MB'
  return (b / 1073741824).toFixed(2) + ' GB'
}

function fmtSpeed(bytesPerSec) {
  if (bytesPerSec < 1024) return bytesPerSec + ' B/s'
  if (bytesPerSec < 1048576) return (bytesPerSec / 1024).toFixed(1) + ' KB/s'
  if (bytesPerSec < 1073741824) return (bytesPerSec / 1048576).toFixed(1) + ' MB/s'
  return (bytesPerSec / 1073741824).toFixed(2) + ' GB/s'
}

const formattedTime = computed(() => {
  return now.value.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
})

const statusText = computed(() => {
  const s = serverStore.activeServer
  if (props.view !== 'server' || !s) {
    const n = serverStore.servers.filter(server => server.tabs.some(tab=>tab.status==='connected')).length
    return n ? t('ui.live',{n}) : t('ui.ready')
  }
  const activeTab = s.tabs.find(t => t.id === s.activeTabId)
  if (activeTab?.status === 'connecting') return t('status.connecting')
  if (activeTab?.status === 'connected') return s.nickname
  if (activeTab?.status === 'error') return t('status.error')
  const anyConnected = s.tabs.some(t => t.status === 'connected')
  if (anyConnected) return `${s.nickname} (${t('status.connected')})`
  return t('status.disconnected')
})

const trafficText = computed(() => {
  if (props.view!=='server' || !settingsStore.showTraffic) return ''
  const srv = serverStore.activeServer
  if (!srv || (!srv.trafficUp && !srv.trafficDown)) return ''
  const parts = []
  if (srv.trafficDown > 0) parts.push('↓ ' + fmtSpeed(srv.trafficDown))
  if (srv.trafficUp > 0) parts.push('↑ ' + fmtSpeed(srv.trafficUp))
  return parts.join('  ')
})

const latencyMs = computed(() => props.view === 'server' ? serverStore.activeServer?.latency ?? null : null)
const latencyText = computed(() => {
  if (latencyMs.value === null) return ''
  return t('status.latency', { ms: latencyMs.value })
})

const notification = computed(() => {
  if (completedMessage.value) return completedMessage.value
  if (progress.value) return progress.value.label
  return null
})

let completeTimer = null
let unlistenSftp = null
let disposed = false

onBeforeUnmount(() => {
  disposed = true
  clearInterval(clockTimer)
  if (completeTimer) clearTimeout(completeTimer)
  unlistenSftp?.()
})

onMounted(async () => {
  clockTimer = setInterval(() => { now.value = new Date() }, 1000)

  unlistenSftp = await listen('sftp-progress', (e) => {
    const { operation, path, bytes_transferred, total_bytes } = e.payload
    const name = (path || '').split('/').pop() || path || '?'
    const arrow = operation === 'upload' ? '↑' : '↓'

    clearTimeout(completeTimer)
    completedMessage.value = null
    progress.value = null
    if (e.payload.status === 'failed') return
    if (e.payload.status === 'completed') {
      const key = operation === 'upload' ? 'status.uploaded' : 'status.downloaded'
      completedMessage.value = t(key, { name })
      completeTimer = setTimeout(() => { completedMessage.value = null }, 5000)
    } else if (total_bytes > 0) {
      const pct = Math.min(Math.round(bytes_transferred / total_bytes * 100), 99)
      progress.value = { arrow, name, pct, label: `${arrow} ${name} ${pct}%`, percentage: pct, determinate: true }
    } else {
      progress.value = { arrow, name, pct: 0, label: `${arrow} ${name} ${fmtBytes(bytes_transferred)}`, percentage: 0, determinate: false }
    }
  })
  if (disposed) unlistenSftp()
})

const isAccent = computed(() => settingsStore.statusbarStyle === 'accent')

const dotClass = computed(() => {
  const base = 'w-2 h-2 rounded-full shrink-0'
  if(props.view!=='server') return base+(serverStore.servers.some(s=>s.tabs.some(tab=>tab.status==='connected'))?' bg-[var(--color-success)]':' bg-[var(--color-text-tertiary)]')
  if (isAccent.value) {
    if (serverStore.activeServer?.tabs.some(t => t.id === serverStore.activeServer?.activeTabId && t.status === 'connected')) return `${base} bg-white`
    if (serverStore.activeServer?.tabs.some(t => t.id === serverStore.activeServer?.activeTabId && t.status === 'connecting')) return `${base} bg-white/70 animate-pulse`
    if (serverStore.activeServer?.tabs.some(t => t.status === 'connected')) return `${base} bg-white/80`
    return `${base} bg-white/40`
  }
  if (serverStore.activeServer?.tabs.some(t => t.id === serverStore.activeServer?.activeTabId && t.status === 'connected')) return `${base} bg-[var(--color-success)]`
  if (serverStore.activeServer?.tabs.some(t => t.id === serverStore.activeServer?.activeTabId && t.status === 'connecting')) return `${base} bg-[var(--color-warning)]`
  if (serverStore.activeServer?.tabs.some(t => t.status === 'connected')) return `${base} bg-[var(--color-success)]`
  return `${base} bg-[var(--color-text-tertiary)]`
})

function getContainerClass() {
  const base = 'border-t border-[var(--color-divider)] flex items-center justify-between h-7 px-4 select-none text-xs shadow-[0_-1px_3px_rgba(0,0,0,0.04)]'
  if (isAccent.value) {
    return `${base} bg-[var(--color-accent)] text-white`
  }
  return `${base} bg-[var(--color-bg-secondary)] text-[var(--color-text-secondary)]`
}

function getDimText() {
  return isAccent.value ? 'text-white/60' : 'text-[var(--color-text-tertiary)]'
}

function getProgressBar() {
  return isAccent.value ? 'bg-white/30' : 'bg-[var(--color-bg-tertiary)]'
}

function getProgressFill() {
  return isAccent.value ? 'bg-white' : 'bg-[var(--color-accent)]'
}
</script>

<template>
  <div :class="getContainerClass()">
    <!-- Progress bar -->
    <div v-if="progress" :class="['absolute bottom-7 left-0 right-0 h-0.5', getProgressBar()]">
      <div
        :class="[
          'h-full transition-[width] duration-300',
          progress.determinate ? getProgressFill() : `${getProgressFill()} animate-pulse`,
        ]"
        :style="{ width: progress.determinate ? progress.percentage + '%' : '60%' }"
      />
    </div>

    <div class="flex items-center gap-2 min-w-0">
      <button
        v-if="settingsStore.showDebug"
        @click="toggleDebug"
        :class="['px-1.5 py-0.5 text-[10px] font-medium rounded transition-colors', isAccent ? 'hover:bg-white/20' : 'hover:bg-[var(--color-bg-tertiary)]']"
      >{{ t('titlebar.debug') }}</button>
      <span :class="dotClass" />
      <span class="truncate">{{ statusText }}</span>
      <span v-if="latencyMs !== null" :class="['shrink-0', getDimText()]">{{ latencyText }}</span>
      <span v-if="trafficText" :class="['shrink-0', getDimText()]">{{ trafficText }}</span>
    </div>

    <div class="flex items-center min-w-[100px] justify-end gap-2">
      <span v-if="notification" :class="['text-xs truncate max-w-[180px]', isAccent ? 'text-white' : 'text-[var(--color-accent)]']">{{ notification }}</span>
      <span :class="['text-xs tabular-nums shrink-0', getDimText()]">{{ formattedTime }}</span>
    </div>
  </div>
</template>
