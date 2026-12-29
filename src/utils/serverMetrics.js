// Keep one record per metric so a missing utility cannot shift subsequent fields.
export const metricsCommand = `export LC_ALL=C
awk '/^cpu / {print; exit}' /proc/stat 2>/dev/null
cores=$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null) && echo "cores $cores"
df -Ph / 2>/dev/null | awk 'NR==2 {print "disk",$2,$3,$5}'
free -m 2>/dev/null | awk '/^Mem:/ {print "mem",$3,$2} /^Swap:/ {print "swap",$3,$2}'
awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {if (t && a!="") print "available",t-a,t}' /proc/meminfo 2>/dev/null
true`

export function parseMetrics(output, previous) {
  const metrics = {}
  for (const line of (output || '').split('\n')) {
    const [key, ...values] = line.trim().split(/\s+/)
    if (key === 'cpu') {
      // guest and guest_nice are already included in user and nice.
      const ticks = values.slice(0, 8).map(Number)
      if (ticks.length < 4 || !ticks.every(Number.isFinite)) continue
      const total = ticks.reduce((sum, n) => sum + n, 0)
      const idle = ticks[3] + (ticks[4] || 0)
      metrics.sample = { total, idle }
      if (previous && total > previous.total && idle >= previous.idle) {
        const busy = 1 - (idle - previous.idle) / (total - previous.total)
        metrics.cpu = Math.max(0, Math.round(busy * 100))
      }
    } else if (key === 'cores' && Number(values[0]) > 0) {
      metrics.cores = values[0]
    } else if (key === 'disk' && /^\d+%$/.test(values[2])) {
      metrics.disk = [values[0], values[1], parseInt(values[2], 10)]
    } else if (key === 'mem' || key === 'swap' || (key === 'available' && !metrics.mem)) {
      const [used, total] = values.map(Number)
      if (!Number.isFinite(used) || !Number.isFinite(total) || used < 0 || total < 0) continue
      const scale = key === 'available' ? 1024 : 1
      metrics[key === 'swap' ? 'swap' : 'mem'] = [
        Math.round(used / scale), Math.round(total / scale), total ? Math.round(used / total * 100) : 0,
      ]
    }
  }
  return metrics
}
