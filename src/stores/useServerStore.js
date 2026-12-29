import { forgetOutput } from '@/utils/terminalOutput'
import { defineStore } from 'pinia'
import { useConnectionStore } from './useConnectionStore'
import { useToast } from '@/composables/useToast'
import { useLogger } from '@/composables/useLogger'
import { useI18n } from '@/composables/useI18n'
import { monitorServer } from '@/composables/monitorServer'

const log = useLogger('ServerStore')
// Each attempt owns its timer and polling. Tab identity survives title changes,
// and closing then reopening the same profile always creates a different owner.
const attempts = new WeakMap()
// A very short session can end before the connect IPC response is delivered.
const pending = new Set()

function stop(tab) {
  const task = attempts.get(tab)
  attempts.delete(tab)
  clearTimeout(task?.timer)
  task?.stopMonitor?.()
  tab._reconnectInfo = undefined
}

function release(store, sessionId) {
  forgetOutput(sessionId)
  if (sessionId) store.disconnect(sessionId).catch(e => log.warn('disconnect', String(e)))
}

function close(tab) {
  stop(tab)
  release(useConnectionStore(), tab.sessionId)
}

function profileFor(server) {
  return useConnectionStore().profiles.find(p => p.id === server.id)
}

function schedule(server, tab, profile, n) {
  stop(tab)
  const max = profile.reconnect_max_attempts || 5
  const seconds = Math.min(30, 2 ** (n - 1))
  tab.status = 'reconnecting'
  tab._reconnectInfo = { n, max, s: seconds, serverId: server.id }
  const task = {}
  attempts.set(tab, task)
  task.timer = setTimeout(() => {
    if (attempts.get(tab) !== task) return
    const fresh = profileFor(server)
    if (!fresh || fresh.reconnect_enabled === false) {
      stop(tab)
      tab.status = 'disconnected'
      return
    }
    connectTab(server, tab, fresh, n)
  }, seconds * 1000)
}

async function connectTab(server, tab, profile, attempt = 0) {
  const store = useConnectionStore()
  const task = {}
  attempts.set(tab, task)
  let sessionId
  const ended = new Set()
  pending.add(ended)
  try {
    sessionId = await store.connect(profile)
    if (ended.has(sessionId)) throw new Error(useI18n().t('status.disconnected'))
  } catch (error) {
    if (attempts.get(tab) !== task) return
    if (attempt && attempt < tab._reconnectInfo.max) {
      schedule(server, tab, profile, attempt + 1)
      return
    }
    stop(tab)
    tab.status = attempt ? 'reconnect_failed' : 'error'
    if (!attempt) useToast().error(`${useI18n().t('status.error')} · ${error}`)
    return
  } finally {
    pending.delete(ended)
  }
  if (attempts.get(tab) !== task) {
    release(store, sessionId)
    return
  }
  if (tab.type !== 'terminal') forgetOutput(sessionId)
  tab.sessionId = sessionId
  tab.status = 'connected'
  tab._reconnectInfo = undefined
  if (tab.type === 'overview') {
    task.stopMonitor = monitorServer(server, sessionId)
    if (!attempt) store.updateLastConnected(server.id)
  }
}

export const useServerStore = defineStore('servers', {
  state: () => ({ servers: [], activeServerId: null }),
  getters: {
    activeServer: state => state.servers.find(s => s.id === state.activeServerId) || null,
  },
  actions: {
    displayName(profile) {
      return profile.name || profile.host
    },

    setTabStatus(sessionId, status) {
      if (!sessionId || status !== 'disconnected') return
      for (const ended of pending) ended.add(sessionId)
      for (const server of this.servers) {
        const tab = server.tabs.find(t => t.sessionId === sessionId)
        if (!tab || tab.status !== 'connected') continue
        stop(tab)
        tab.sessionId = null
        tab.status = 'disconnected'
        const profile = profileFor(server)
        if (profile && profile.reconnect_enabled !== false) schedule(server, tab, profile, 1)
        return
      }
    },

    cancelReconnect(serverId, tabId = 'overview') {
      const server = this.servers.find(s => s.id === serverId)
      const tab = server?.tabs.find(t => t.id === tabId)
      if (tab?.status !== 'reconnecting') return
      stop(tab)
      tab.status = 'disconnected'
    },

    retryReconnect(serverId, tabId = 'overview') {
      const server = this.servers.find(s => s.id === serverId)
      const tab = server?.tabs.find(t => t.id === tabId)
      if (!tab || !['error', 'disconnected', 'reconnect_failed'].includes(tab.status)) return
      const profile = profileFor(server)
      if (!profile) return
      tab.status = 'connecting'
      return connectTab(server, tab, profile)
    },

    async openServer(profile) {
      this.activeServerId = profile.id
      if (this.activeServer) return this.retryReconnect(profile.id)
      this.servers.push({
        id: profile.id, nickname: this.displayName(profile), host: profile.host,
        tabs: [{ id: 'overview', type: 'overview', title: 'Overview', sessionId: null, status: 'connecting' }],
        activeTabId: 'overview', previousActiveTabId: null,
        latency: null, trafficUp: 0, trafficDown: 0,
      })
      const server = this.activeServer
      return connectTab(server, server.tabs[0], profile)
    },

    closeServer(profileId) {
      const index = this.servers.findIndex(s => s.id === profileId)
      if (index < 0) return
      for (const tab of this.servers[index].tabs) close(tab)
      this.servers.splice(index, 1)
      if (this.activeServerId === profileId) {
        this.activeServerId = this.servers.at(-1)?.id || null
      }
    },

    addTerminalTab(profileId) {
      return this._addTab(profileId, 'terminal', 'Terminal')
    },

    addFileManagerTab(profileId) {
      return this._addTab(profileId, 'filemanager', 'Files')
    },

    async _addTab(profileId, type, label) {
      const server = this.servers.find(s => s.id === profileId)
      if (!server) return
      const profile = profileFor(server)
      if (!profile) return
      const id = crypto.randomUUID()
      const num = server.tabs.filter(t => t.type === type).length + 1
      server.tabs.push({ id, type, title: `${label} ${num}`, sessionId: null, status: 'connecting' })
      this.setActiveTab(profileId, id)
      return connectTab(server, server.tabs.at(-1), profile)
    },

    removeTab(profileId, tabId) {
      const server = this.servers.find(s => s.id === profileId)
      const tab = server?.tabs.find(t => t.id === tabId)
      if (!tab || tab.type === 'overview') return
      close(tab)
      server.tabs.splice(server.tabs.indexOf(tab), 1)
      if (server.activeTabId === tabId) this.setActiveTab(profileId, server.tabs.at(-1).id)
    },

    setActiveTab(profileId, tabId) {
      const server = this.servers.find(s => s.id === profileId)
      if (!server?.tabs.some(t => t.id === tabId)) return
      server.previousActiveTabId = server.activeTabId
      server.activeTabId = tabId
    },
  },
})
