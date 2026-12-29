import { watch } from 'vue'
import { invoke } from '@/utils/ipc'
import { useSettingsStore } from '@/stores/useSettingsStore'

// Ignore late responses after settings change, disconnect or tab disposal.
function poll(ms, request, apply) {
  let stopped = false
  let pending = false
  const timer = setInterval(async () => {
    if (pending) return
    pending = true
    const start = performance.now()
    try {
      const result = await request()
      if (!stopped) apply(result, performance.now() - start)
    } catch {
      if (!stopped) apply(null, null)
    } finally {
      pending = false
    }
  }, ms)
  return () => {
    stopped = true
    clearInterval(timer)
  }
}

export function monitorServer(server, sessionId) {
  const settings = useSettingsStore()
  const stopPing = watch(() => settings.pingIntervalSecs, (seconds, _, cleanup) => {
    cleanup(poll(Math.max(5, seconds) * 1000, () => invoke('ping', { sessionId }), (_, elapsed) => {
      server.latency = elapsed == null ? null : Math.round(elapsed)
    }))
  }, { immediate: true })
  const stopTraffic = watch(() => settings.showTraffic, (enabled, _, cleanup) => {
    server.trafficUp = server.trafficDown = 0
    if (!enabled) return
    let previous
    cleanup(poll(5000, () => invoke('server_traffic', { sessionId }), stats => {
      const now = performance.now()
      const rate = key => stats && previous && now > previous.time
        ? Math.max(0, Math.round((stats[key] - previous[key]) * 1000 / (now - previous.time)))
        : 0
      server.trafficUp = rate('tx_bytes')
      server.trafficDown = rate('rx_bytes')
      previous = stats && { ...stats, time: now }
    }))
  }, { immediate: true })
  return () => {
    stopPing()
    stopTraffic()
    server.latency = null
    server.trafficUp = server.trafficDown = 0
  }
}
