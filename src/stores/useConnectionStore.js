import { defineStore } from 'pinia'
import { invoke } from '@/utils/ipc'
import { useLogger } from '@/composables/useLogger'

const log = useLogger('ConnStore')

export const useConnectionStore = defineStore('connections', {
  state: () => ({
    profiles: [],
  }),

  actions: {
    async saveProfile(profile) {
      const saved = await invoke('save_connection', { profile })
      const idx = this.profiles.findIndex(p => p.id === saved.id)
      if (idx >= 0) {
        this.profiles[idx] = saved
      } else {
        this.profiles.push(saved)
      }
      return saved
    },

    async deleteProfile(id) {
      await invoke('delete_connection', { id })
      this.profiles = this.profiles.filter(p => p.id !== id)
    },

    connect(profile) {
      return invoke('connect', { profile })
    },

    async disconnect(sessionId) {
      await invoke('disconnect', { sessionId })
    },

    updateLastConnected(id) {
      const profile = this.profiles.find(p => p.id === id)
      if (profile) {
        profile.last_connected = Date.now() / 1000
        this.saveProfile(profile).catch(e => log.warn('last connected', String(e)))
      }
    },
  },
})
