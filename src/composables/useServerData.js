import { metricsCommand, parseMetrics } from '@/utils/serverMetrics'
import { ref, watch, onBeforeUnmount } from 'vue'
import { invoke } from '@/utils/ipc'
import { useSettingsStore } from '@/stores/useSettingsStore'
import { useLogger } from '@/composables/useLogger'

function execWithTimeout(sessionId, command, timeoutMs = 6000) {
  if (!sessionId) return Promise.resolve(null)
  const work = invoke('exec_command', { sessionId, command })
    .then(r => (typeof r === 'string' ? r : String(r ?? '')).trim())
    .catch(() => null)
  let tid
  const timeout = new Promise(resolve => { tid = setTimeout(() => resolve(null), timeoutMs) })
  return Promise.race([work, timeout]).finally(() => clearTimeout(tid))
}

async function safeExec(sessionId, command, timeoutMs = 6000) {
  try { return await execWithTimeout(sessionId, command, timeoutMs) } catch { return null }
}

/**
 * fetchDynamic() — polled on interval: CPU / memory / disk / swap
 * fetchStatic()  — fired once:       hostname, OS, kernel, uptime, timezone, all IPs, geo
 */
export function useServerData(sessionIdRef) {
  const settings = useSettingsStore()

  const hostname  = ref(null)
  const osInfo    = ref(null)
  const kernelVer = ref(null)
  const uptime    = ref(null)
  const timezone  = ref(null)
  let previousCpu
  const cpuCores  = ref(null)
  const cpuPercent = ref(null)

  const memoryUsedMib  = ref(null)
  const memoryTotalMib = ref(null)
  const memoryPercent  = ref(null)

  const swapUsedMib  = ref(null)
  const swapTotalMib = ref(null)
  const swapPercent  = ref(null)

  const diskTotal  = ref(null)
  const diskUsed   = ref(null)
  const diskPercent = ref(null)

  const allIps      = ref([])          // string[] — IPv4 + IPv6
  const geoLocation = ref(null)

  const portList    = ref([])          // { port, address, pid, process }[] — fetched manually
  const portLoading = ref(false)
  const portError   = ref(null)

  const staticLoading = ref(false)
  const firstLoadDone = ref(false)

  const log = useLogger('ServerData')

  let disposed = false
  let timer = null
  let inflightDynamic = false
  let inflightStatic = false
  let staticCache = null   // cached hostname/os/kernel/timezone/ips/geo across reconnects
  const dataStale = ref(false)  // true when a command failed ≥2 consecutive times
  // Per-command consecutive failure counters
  const cmdFails = {
    cpu: 0, cores: 0, disk: 0, mem: 0, swap: 0,
    hostname: 0, os: 0, ips: 0, kernel: 0, uptime: 0, tz: 0,
  }

  function markFail(key) { cmdFails[key]++; if (cmdFails[key] >= 2) dataStale.value = true }
  function markOk(key)   { cmdFails[key] = 0 }
  function clearStaleIfAllOk() {
    if (Object.values(cmdFails).every(v => v === 0)) dataStale.value = false
  }

  // ── Client-side geo lookup (replaces slow SSH curls) ─────────────
  function isPrivateIpv4(ip) {
    const parts = ip.split('.').map(Number)
    if (parts.length !== 4 || parts.some(n => !Number.isInteger(n) || n < 0 || n > 255)) return true
    const [a, b] = parts
    return a === 10 ||
      a === 127 ||
      (a === 172 && b >= 16 && b <= 31) ||
      (a === 192 && b === 168) ||
      (a === 169 && b === 254)
  }

  async function fetchGeoLocation() {
    if (!settings.showGeoLookup) {
      geoLocation.value = null
      if (staticCache) staticCache.geoLocation = null
      return
    }

    const ips = allIps.value
    if (!ips.length) return
    // Find first public IPv4 (skip loopback, private, link-local)
    const publicIp = ips.find(ip => ip.includes('.') && !ip.includes(':') && !isPrivateIpv4(ip))
    if (!publicIp) return
    try {
      const res = await fetch(`https://ip-api.com/json/${publicIp}?fields=country,city,lat,lon`)
      if (!res.ok) return
      const g = await res.json()
      if (!disposed && settings.showGeoLookup && g.lat != null && g.lon != null) {
        geoLocation.value = { lat: Number(g.lat), lng: Number(g.lon), label: [g.city, g.country].filter(Boolean).join(', ') }
        // Update cache so geo persists across reconnects
        if (staticCache) staticCache.geoLocation = geoLocation.value
      }
    } catch { /* geo is non-critical */ }
  }

  // ── fetchDynamic ─────────────────────────────────────────────────
  async function fetchDynamic() {
    const sid = sessionIdRef.value
    if (disposed || inflightDynamic || !sid) return
    inflightDynamic = true
    try {
      const raw = await safeExec(sid, metricsCommand)
      if (disposed || sid !== sessionIdRef.value) return
      const metrics = parseMetrics(raw, previousCpu)
      if (metrics.sample) previousCpu = metrics.sample
      if (metrics.cpu == null && (!metrics.sample || cpuPercent.value == null)) {
        // First sample, or a host without Linux CPU counters.
        const idle = await safeExec(sid, "LC_ALL=C top -bn1 2>/dev/null | awk '/Cpu[(]s[)]/ {for (i=2;i<=NF;i++) if ($i ~ /^id/) {print $(i-1); exit}}'")
        if (disposed || sid !== sessionIdRef.value) return
        if (idle && Number(idle) >= 0 && Number(idle) <= 100) metrics.cpu = Math.round(100 - Number(idle))
      }
      for (const key of ['cpu', 'cores', 'mem', 'swap', 'disk']) {
        if (metrics[key] != null || (key === 'cpu' && metrics.sample)) markOk(key)
        else markFail(key)
      }
      if (metrics.cpu != null) cpuPercent.value = metrics.cpu
      if (metrics.cores) cpuCores.value = metrics.cores
      if (metrics.disk) [diskTotal.value, diskUsed.value, diskPercent.value] = metrics.disk
      if (metrics.mem) [memoryUsedMib.value, memoryTotalMib.value, memoryPercent.value] = metrics.mem
      if (metrics.swap) [swapUsedMib.value, swapTotalMib.value, swapPercent.value] = metrics.swap
      clearStaleIfAllOk()
    } finally {
      firstLoadDone.value = true
      inflightDynamic = false
    }
  }

  // ── fetchStatic ──────────────────────────────────────────────────
  // 5 commands: hostname, os, ips, kernel, uptime, timezone. Geo is client-side.
  // Cached after first successful fetch.
  async function fetchStatic() {
    if (disposed || inflightStatic) return
    const sid = sessionIdRef?.value
    if (!sid) return

    // Return cached static data if available (same session reconnect)
    if (staticCache) {
      hostname.value = staticCache.hostname
      osInfo.value = staticCache.osInfo
      kernelVer.value = staticCache.kernelVer
      timezone.value = staticCache.timezone
      allIps.value = staticCache.allIps
      geoLocation.value = staticCache.geoLocation
      staticLoading.value = false
      return
    }

    inflightStatic = true
    staticLoading.value = true
    const t0 = performance.now()
    const sidTag = sid.slice(0, 8)
    try {
      // Gather all IPs (IPv4 + IPv6), one-per-line output
      const ipCmd = "(hostname -I 2>/dev/null; ip -6 addr show scope global 2>/dev/null | grep -oP '(?<=inet6 )[\\da-f:]+(?=/)') | tr ' ' '\\n' | grep -v '^$' | grep -v '^fe80'"

      const cmdNames = ['hostname', 'os', 'ips', 'kernel', 'uptime', 'tz']
      const t1 = performance.now()
      const settled = await Promise.allSettled([
        safeExec(sid, 'hostname 2>/dev/null'),                                                                        // 0
        safeExec(sid, "cat /etc/os-release 2>/dev/null | grep PRETTY_NAME | cut -d'\"' -f2 || uname -sr 2>/dev/null"), // 1
        safeExec(sid, ipCmd),                                                                                          // 2  all IPs
        safeExec(sid, 'uname -r 2>/dev/null'),                                                                         // 3
        safeExec(sid, "uptime -p 2>/dev/null | cut -d' ' -f2- || uptime 2>/dev/null | awk -F'up ' '{print $2}' | awk -F',' '{print $1}'"), // 4
        safeExec(sid, 'timedatectl show -p Timezone --value 2>/dev/null || cat /etc/timezone 2>/dev/null || readlink /etc/localtime 2>/dev/null | sed "s|.*/zoneinfo/||"'), // 5
      ])
      const elapsed = Math.round(performance.now() - t1)

      if (disposed) return
      const v = settled.map(r => (r.status === 'fulfilled' ? r.value : null))

      // Log each command result
      settled.forEach((r, i) => {
        const ok = r.status === 'fulfilled' && r.value !== null
        if (ok) markOk(cmdNames[i]); else markFail(cmdNames[i])
        log.debug(`[${sidTag}] ${cmdNames[i]}: ${ok ? 'OK' : 'FAIL'}`, ok ? undefined : { status: r.status })
      })

      if (v[0]) hostname.value = v[0]
      if (v[1]) osInfo.value = v[1]
      if (v[2]) allIps.value = v[2].split(/\n/).map(s => s.trim()).filter(Boolean)
      if (v[3]) kernelVer.value = v[3]
      if (v[4]) uptime.value = v[4]
      if (v[5]) timezone.value = v[5]

      // Populate cache for reconnects
      staticCache = {
        hostname: hostname.value,
        osInfo: osInfo.value,
        kernelVer: kernelVer.value,
        timezone: timezone.value,
        allIps: allIps.value,
        geoLocation: geoLocation.value,
      }

      const totalMs = Math.round(performance.now() - t0)
      log.info(`[${sidTag}] static fetched in ${totalMs}ms (cmds:${elapsed}ms) host=${hostname.value} ips=${allIps.value.length}`)
    } finally {
      staticLoading.value = false
      inflightStatic = false
    }

    // Fire-and-forget client-side geo (non-blocking)
    fetchGeoLocation()
  }

  // ── fetchPorts ────────────────────────────────────────────────────
  function parseSsOutput(raw) {
    if (!raw) return []
    const lines = raw.split('\n').filter(Boolean)
    const result = []
    // Detect if we got process info (ss -tlnp / netstat -tlnp) or bare ports (ss -tln / netstat -an)
    const hasProcess = /\busers:\(/.test(raw)
    for (const line of lines) {
      if (/^(State|Proto)\s/i.test(line)) continue
      // Extract local address:port before the peer address (*:* or equivalent)
      const addrMatch = line.match(/(\S+):(\d{1,5})\s+\S+:\*|(\S+):(\d{1,5})\s+\S+:\d+/)
      if (!addrMatch) continue
      const address = addrMatch[1] || addrMatch[3]
      const port = parseInt(addrMatch[2] || addrMatch[4], 10)
      if (!port || port < 0 || port > 65535) continue

      let pid = null
      let process = null
      if (hasProcess) {
        const procMatch = line.match(/users:\(\(\"(.+?)\",pid=(\d+)/)
        if (procMatch) { process = procMatch[1]; pid = parseInt(procMatch[2], 10) }
      }
      // Clean up IPv6 bracket notation
      const displayAddr = address.replace(/^\[|\]$/g, '')
      result.push({ port, address: displayAddr, pid, process })
    }
    return result
  }

  async function fetchPorts() {
    if (disposed || portLoading.value) return
    const sid = sessionIdRef?.value
    if (!sid) return
    portLoading.value = true
    portError.value = null
    const sidTag = sid.slice(0, 8)
    try {
      // Fallback chain: ss -tlnp (Linux root) → ss -tln (Linux non-root) → netstat -tlnp → netstat -an | grep LISTEN
      let raw = await safeExec(sid, "ss -tlnp 2>/dev/null || ss -tln 2>/dev/null || netstat -tlnp 2>/dev/null || netstat -an 2>/dev/null | grep LISTEN", 8000)
      // If netstat -an fallback was used, we may have only the LISTEN lines
      if (raw) {
        portList.value = parseSsOutput(raw)
        log.info(`[${sidTag}] ports fetched: ${portList.value.length} entries`)
      } else {
        portList.value = []
        portError.value = 'No output from port command'
      }
    } catch (e) {
      portList.value = []
      portError.value = e?.message || String(e)
      log.warn(`[${sidTag}] ports fetch failed: ${portError.value}`)
    } finally {
      portLoading.value = false
    }
  }

  // ── refreshStatic ─────────────────────────────────────────────────
  function refreshStatic() {
    staticCache = null
    fetchStatic()
    fetchPorts()
  }

  // ── Polling ─────────────────────────────────────────────────────
  function startPolling() {
    if (disposed) return
    stopPolling()
    fetchDynamic()
    fetchStatic()
    const ms = Math.max(3, settings.monitorRefreshSecs) * 1000
    timer = setInterval(fetchDynamic, ms)
  }

  function stopPolling() { clearInterval(timer); timer = null }

  watch(sessionIdRef, (sid) => { if (sid && !disposed) startPolling(); else if (!sid) stopPolling() }, { immediate: true })
  watch(() => settings.monitorRefreshSecs, () => {
    if (!sessionIdRef.value || disposed) return
    stopPolling()
    timer = setInterval(fetchDynamic, Math.max(3, settings.monitorRefreshSecs) * 1000)
  })
  watch(() => settings.showGeoLookup, (enabled) => {
    if (enabled) fetchGeoLocation()
    else {
      geoLocation.value = null
      if (staticCache) staticCache.geoLocation = null
    }
  })
  onBeforeUnmount(() => { disposed = true; stopPolling(); staticCache = null })

  return {
    hostname, osInfo, kernelVer, uptime, timezone,
    cpuCores, cpuPercent,
    memoryUsedMib, memoryTotalMib, memoryPercent,
    swapUsedMib, swapTotalMib, swapPercent,
    diskTotal, diskUsed, diskPercent,
    allIps, geoLocation,
    portList, portLoading, portError, fetchPorts,
    staticLoading, firstLoadDone, dataStale,
    refreshStatic,
  }
}
