<script setup>
import { ref, onMounted, onBeforeUnmount, onErrorCaptured, watch, nextTick, defineAsyncComponent, computed } from 'vue'
import { PanelLeftOpen, Moon, Sun, Plus, Power } from '@lucide/vue'
import BatchView from './sidebar/BatchView.vue'
import ConnectionDialog from '../connection/ConnectionDialog.vue'
import Sidebar from './Sidebar.vue'
import MainTabBar from './MainTabBar.vue'
import StatusBar from './StatusBar.vue'
import WelcomeScreen from './WelcomeScreen.vue'
import Toast from '../common/Toast.vue'
import DebugPanel from './DebugPanel.vue'
import HostKeyDialog from '../connection/HostKeyDialog.vue'
import VersionCheck from './VersionCheck.vue'
import SettingsOverlay from './sidebar/SettingsView.vue'
const LocalTerminalOverlay = defineAsyncComponent(() => import('@/components/terminal/LocalTerminalOverlay.vue'))
import RoseSpinner from '@/components/common/RoseSpinner.vue'

// Heavy components loaded on demand to reduce initial bundle size
const ServerOverview = defineAsyncComponent(() => import('../server/ServerOverview.vue'))
const TerminalContainer = defineAsyncComponent(() => import('../terminal/TerminalContainer.vue'))
const FileManager = defineAsyncComponent(() => import('../filemanager/FileManager.vue'))
import { useConnectionStore } from '@/stores/useConnectionStore'
import { useServerStore } from '@/stores/useServerStore'
import { useSettingsStore } from '@/stores/useSettingsStore'
import { useTheme } from '@/composables/useTheme'
import { useToast } from '@/composables/useToast'
import { useLogger } from '@/composables/useLogger'
import { useI18n } from '@/composables/useI18n'
import { routeOutput, forgetOutput } from '@/utils/terminalOutput'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'

const log = useLogger('AppShell')
const { init: initI18n, t } = useI18n()

const connectionStore = useConnectionStore()
const serverStore = useServerStore()
const settingsStore = useSettingsStore()
const { init: initTheme } = useTheme()
const { state: toast, close: closeToast, error: showError } = useToast()

const sidebar = ref()
const collapsed = ref(false)
const dialog = ref(false)
const editing = ref(null)
const saving = ref(false)
const formError = ref('')
const ready = ref(false)
const batch = ref(false)
const view = computed(() => showSettingsOverlay.value ? 'settings' : showLocalTerminal.value ? 'terminal' : batch.value ? 'batch' : serverStore.activeServer ? 'server' : 'home')
const showSettingsOverlay = ref(false)
const showLocalTerminal = ref(false)
const terminalAlive = ref(false)
const localTerminal = ref(null)
const hostKeyDialog = ref(null)

log.info('setup start')

const win = getCurrentWindow()

const title = computed(() => {
  const s = view.value==='server' && serverStore.activeServer
  return s ? `${s.nickname} - Eussh` : 'Eussh'
})

watch(title, (t) => { try { win.setTitle(t) } catch {} }, { immediate: true })

function navigate(id) {
  if (id === 'new') return edit()
  if (id==='settings' && showSettingsOverlay.value) {
    showSettingsOverlay.value=false
    return
  }
  if (id === 'search') {
    collapsed.value = false
    nextTick(() => sidebar.value.search())
    return
  }
  batch.value = id === 'batch'
  showSettingsOverlay.value = id === 'settings'
  showLocalTerminal.value = id === 'terminal'
  if (showLocalTerminal.value) terminalAlive.value = true
  if (id === 'home') serverStore.activeServerId = null
}

function connect(profile) {
  navigate('server')
  serverStore.openServer(profile)
}

function edit(profile = null) {
  formError.value=''
  editing.value = profile
  dialog.value = true
}

async function submit(profile, open) {
  if (saving.value) return
  saving.value = true
  try {
    const saved = await connectionStore.saveProfile(profile)
    dialog.value = false
    if (open) connect(saved)
    else useToast().show(t('ui.saved'), 'success')
  } catch (error) { formError.value=String(error) }
  finally { saving.value = false }
}

async function remove(id) {
  try {
    await connectionStore.deleteProfile(id)
    serverStore.closeServer(id)
    dialog.value = false
  } catch (error) { formError.value=String(error) }
}

function shortcut(e) {
  if (dialog.value || e.isComposing || e.repeat || document.querySelector('[role="dialog"],dialog[open]')) return
  if (e.key === 'Escape' && batch.value && !e.target.matches('input,textarea')) batch.value = false
  if (!(e.metaKey || e.ctrlKey) || e.shiftKey || e.altKey || (e.ctrlKey && e.target.closest('.xterm'))) return
  const id = {k:'search',n:'new',b:'sidebar',',':'settings',j:'terminal',e:'batch'}[e.key.toLowerCase()]
  if (!id) return
  e.preventDefault()
  if (id === 'sidebar') collapsed.value = !collapsed.value
  else navigate(id)
}

function handleLocalTerminalClose() {
  showLocalTerminal.value = false
  terminalAlive.value = false
}

const unlisteners = []
let disposed = false
async function subscribe(name, handler) {
  if (disposed) return
  const off = await listen(name, handler)
  if (disposed) off()
  else unlisteners.push(off)
}

onBeforeUnmount(() => {
  window.removeEventListener('keydown',shortcut)
  disposed = true
  unlisteners.forEach(off => off())
  for (const server of [...serverStore.servers]) serverStore.closeServer(server.id)
})

watch(() => settingsStore.showDebug, value => log.setLoggingEnabled(value))

// Catch Vue rendering errors
onErrorCaptured((err, instance, info) => {
  const msg = err instanceof Error ? err.message : String(err)
  log.error(`Vue error in ${instance?.$options?.name || instance?.type?.name || '?'}: ${msg}`, { info, stack: err?.stack })
  showError(`Render error: ${msg}`)
  return false // prevent propagation
})

onMounted(async () => {
  log.info('onMounted start')
  try {
    log.info('loading settings')
    const config = await settingsStore.load()
    if (disposed) return
    log.info('settings loaded', settingsStore.theme)

    // Apply debug logging toggle
    log.setLoggingEnabled(settingsStore.showDebug)
    log.info('initI18n')
    initI18n(settingsStore.language)

    log.info('initTheme')
    initTheme()

    log.info('applyTheme')
    settingsStore.applyTheme()

    await subscribe('terminal-data', event => routeOutput(event.payload))
    await subscribe('local-terminal-data', event => routeOutput(event.payload))

    log.info('listening for connection-status')
    await subscribe('connection-status', (event) => {
      const { session_id, status, message } = event.payload
      log.info(`connection-status: ${status}`, { session_id, message })
      if (status === 'error' || status === 'disconnected') hostKeyDialog.value?.dismiss(session_id)
      if (status === 'disconnected') {
        forgetOutput(session_id)
        if (localTerminal.value?.sessionId === session_id) handleLocalTerminalClose()
      }
      serverStore.setTabStatus(session_id, status)
    })

    log.info('listening for debug-event')
    await subscribe('debug-event', (event) => {
      const { session_id, level, source, message, elapsed_ms } = event.payload
      const tag = session_id ? `[${session_id.slice(0, 8)}] ${source}` : source
      const msg = elapsed_ms != null ? `${message} (${elapsed_ms}ms)` : message
      switch (level) {
        case 'error': log.error(`[Rust] ${msg}`, { tag }); break
        case 'warn':  log.warn(`[Rust] ${msg}`, { tag }); break
        default:      log.info(`[Rust] ${msg}`, { tag }); break
      }
    })
    log.info('listening for host-key-verify')
    await subscribe('host-key-verify', (event) => {
      log.info('host-key-verify', event.payload)
      hostKeyDialog.value?.show(event.payload)
    })

    connectionStore.profiles = config?.connections || []
    ready.value = true
    window.addEventListener('keydown', shortcut)
  } catch (e) {
    log.error('onMounted crashed', { message: e?.message, stack: e?.stack })
  }
})
</script>

<template>
    <div class="app-shell h-screen flex flex-col bg-[var(--color-bg-primary)] text-[var(--color-text-primary)]">
    <div class="flex flex-1 overflow-hidden min-h-0">
      <Sidebar v-show="!collapsed" ref="sidebar" :view="view" @toggle="collapsed=true" @navigate="navigate" @connect="connect" @edit="edit"/>
      <main class="flex-1 min-w-0 flex flex-col">
        <header class="workspace-bar">
          <button v-if="collapsed" class="icon-btn" :title="t('ui.sidebar')" @click="collapsed=false"><PanelLeftOpen/></button>
          <strong class="truncate">{{view==='server' ? serverStore.activeServer.nickname : t(view==='home'?'ui.workspace':'activity.'+view)}}</strong>
          <span v-if="view==='server'" class="subtle truncate">{{serverStore.activeServer.host}}</span>
          <div class="flex-1"/>
          <button class="icon-btn" :title="t('ui.theme')" @click="settingsStore.setTheme(settingsStore.isDark?'light':'dark')">
            <Sun v-if="settingsStore.isDark"/><Moon v-else/>
          </button>
          <button v-if="view==='server'" class="icon-btn" :title="t('sidebar.disconnect')" @click="serverStore.closeServer(serverStore.activeServerId)"><Power/></button>
          <button v-else class="btn" @click="edit()"><Plus/>{{t('connection.newTitle')}}</button>
        </header>
        <div class="flex flex-col flex-1 overflow-hidden min-w-0 relative">
          <MainTabBar v-if="view==='server'"/>
          <BatchView v-show="batch"/>
          <div v-show="view==='home' || view==='server'" class="flex-1 relative min-h-0">
            <WelcomeScreen v-if="view==='home'" @navigate="navigate" @connect="connect"/>
            <!-- Render all servers, keep them alive, only show the active one -->
            <div
              v-for="srv in serverStore.servers"
              :key="srv.id"
              v-show="view==='server' && srv.id === serverStore.activeServerId"
              class="absolute inset-0"
            >
              <div
                v-for="tab in srv.tabs"
                :key="tab.id"
                :class="['absolute inset-0', tab.id===srv.activeTabId?'pane-visible':'pane-hidden']"
                :inert="tab.id!==srv.activeTabId"
              >
                <ServerOverview
                  v-if="tab.type === 'overview' && tab.sessionId"
                  :key="tab.sessionId"
                  :server-id="srv.id"
                  :session-id="tab.sessionId"
                  :host="srv.host"
                />
                <TerminalContainer
                  v-if="tab.type === 'terminal'"
                  :session-id="tab.sessionId || ''"
                  :is-active="view==='server' && srv.id === serverStore.activeServerId && tab.id === srv.activeTabId"
                />
                <FileManager
                  v-if="tab.type === 'filemanager' && tab.sessionId"
                  :key="tab.sessionId"
                  :session-id="tab.sessionId"
                  :is-active="view==='server' && srv.id === serverStore.activeServerId && tab.id === srv.activeTabId"
                />
                <div v-if="!tab.sessionId" class="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-[var(--color-bg-primary)]/80">
                  <RoseSpinner v-if="tab.status === 'connecting'" :rose-scale="2" :text="t('status.connecting')" />
                  <template v-else-if="tab.status === 'reconnecting'">
                    <p class="text-sm text-[var(--color-accent)]">{{ t('reconnect.trying', tab._reconnectInfo) }}</p>
                    <button class="text-xs text-[var(--color-accent)]" @click="serverStore.cancelReconnect(srv.id, tab.id)">
                      {{ t('reconnect.cancel') }}
                    </button>
                  </template>
                  <template v-else>
                    <p class="text-sm text-[var(--color-danger)]">{{ t(tab.status === 'reconnect_failed' ? 'reconnect.failed' : 'status.' + tab.status) }}</p>
                    <button class="px-3 py-1 text-xs rounded-lg bg-[var(--color-accent)] text-white" @click="serverStore.retryReconnect(srv.id, tab.id)">
                      {{ t('reconnect.retry') }}
                    </button>
                  </template>
                </div>
              </div>
            </div>
          </div>
        <SettingsOverlay v-if="showSettingsOverlay" @close="showSettingsOverlay = false" />
        <LocalTerminalOverlay ref="localTerminal" v-if="terminalAlive" :visible="showLocalTerminal" @close="handleLocalTerminalClose" />
        </div>
      </main>
    </div>
    <ConnectionDialog v-if="dialog" visible :connection="editing" :busy="saving" :failure="formError" :show-delete="!!editing" @close="dialog=false" @saved="submit" @delete="remove"/>
    <StatusBar :view="view"/>
    <Toast
      :visible="toast.visible"
      :message="toast.message"
      :type="toast.type"
      @close="closeToast"
    />
    <HostKeyDialog ref="hostKeyDialog" />
    <DebugPanel />
    <VersionCheck v-if="ready"/>
  </div>
</template>

<style scoped>
.workspace-bar{height:56px;flex:none;border-bottom:1px solid var(--color-divider);display:flex;gap:12px;align-items:center;padding:0 22px;font-size:14px}
.workspace-bar .btn{height:32px;font-size:12px;padding:0 11px}
</style>
