// The shell can print its prompt before connect resolves or xterm is mounted.
// Keep a bounded backlog for sessions without a renderer.
const writers = new Map()
const pending = new Map()
const maxBytes = 128 * 1024

export function routeOutput({ session_id: id, data }) {
  const bytes = new Uint8Array(data)
  const write = writers.get(id)
  if (write) return write(bytes)
  if (!pending.has(id)) {
    if (pending.size >= 32) pending.delete(pending.keys().next().value)
    pending.set(id, { chunks: [], length: 0 })
  }
  const queue = pending.get(id)
  queue.chunks.push(bytes)
  queue.length += bytes.length
  while (queue.length > maxBytes || queue.chunks.length > 512) {
    queue.length -= queue.chunks.shift().length
  }
}

export function attachOutput(id, write) {
  writers.set(id, write)
  const queue = pending.get(id)
  pending.delete(id)
  queue?.chunks.forEach(bytes => write(bytes))
  return () => writers.delete(id)
}

export function forgetOutput(id) {
  pending.delete(id)
  writers.delete(id)
}
