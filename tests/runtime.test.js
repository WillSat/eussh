import test, { after, beforeEach } from 'node:test'
import assert from 'node:assert/strict'
import { createServer } from 'vite'
import { createPinia, setActivePinia } from 'pinia'
import { parseMetrics } from '../src/utils/serverMetrics.js'
import { attachOutput, routeOutput } from '../src/utils/terminalOutput.js'

const vite = await createServer({ server: { middlewareMode: true, hmr: false, watch: null }, optimizeDeps: { noDiscovery: true } })
after(() => vite.close())
const { useServerStore } = await vite.ssrLoadModule('/src/stores/useServerStore.js')
const { useConnectionStore } = await vite.ssrLoadModule('/src/stores/useConnectionStore.js')
const { useFileManagerStore } = await vite.ssrLoadModule('/src/stores/useFileManagerStore.js')
const flush = () => new Promise(resolve => setImmediate(resolve))
let servers, connections, released, calls
const a = { id: 'a' }
const b = { id: 'b' }

beforeEach(t => {
  setActivePinia(createPinia())
  t.mock.timers.enable({ apis: ['setInterval', 'setTimeout'] })
  released = []
  calls = []
  globalThis.window = { __TAURI_INTERNALS__: { invoke: async (cmd, args) => calls.push([cmd, args.sessionId]) } }
  servers = useServerStore()
  connections = useConnectionStore()
  connections.profiles = [a, b]
  connections.updateLastConnected = () => {}
  connections.connect = async p => p.id
  connections.disconnect = async id => released.push(id)
})

test('a late connection cannot overwrite a reopened server', async () => {
  const pending = Promise.withResolvers()
  connections.connect = () => pending.promise
  const first = servers.openServer(a)
  servers.closeServer(a.id)
  connections.connect = async () => 'second'
  await servers.openServer(a)
  pending.resolve('first')
  await first
  assert.deepEqual(released, ['first'])
  assert.equal(servers.activeServer.tabs[0].sessionId, 'second')
})

test('parallel overview retries are independent and polling uses the new session', async t => {
  await servers.openServer(a)
  await servers.openServer(b)
  servers.setTabStatus('a', 'disconnected')
  servers.setTabStatus('b', 'disconnected')
  servers.cancelReconnect('a')
  connections.connect = async p => p.id + '-new'
  t.mock.timers.tick(1000)
  await flush()
  assert.equal(servers.servers[0].tabs[0].status, 'disconnected')
  assert.equal(servers.servers[1].tabs[0].sessionId, 'b-new')
  t.mock.timers.tick(5000)
  await flush()
  assert.deepEqual(calls, [['ping', 'b-new'], ['server_traffic', 'b-new']])
})

test('cancel during reconnect releases the late session', async t => {
  await servers.openServer(a)
  const pending = Promise.withResolvers()
  connections.connect = () => pending.promise
  servers.setTabStatus('a', 'disconnected')
  t.mock.timers.tick(1000)
  servers.cancelReconnect('a')
  pending.resolve('late')
  await flush()
  assert.deepEqual(released, ['late'])
  assert.equal(servers.activeServer.tabs[0].status, 'disconnected')
})

test('duplicate disconnect events do not multiply retries', async t => {
  connections.profiles = [{ ...a, reconnect_max_attempts: 2 }]
  await servers.openServer(a)
  let count = 0
  connections.connect = async () => { count++; throw Error('offline') }
  servers.setTabStatus('a', 'disconnected')
  servers.setTabStatus('a', 'disconnected')
  t.mock.timers.tick(1000)
  await flush()
  t.mock.timers.tick(1999)
  assert.equal(count, 1)
  t.mock.timers.tick(1)
  await flush()
  assert.equal(count, 2)
  assert.equal(servers.activeServer.tabs[0].status, 'reconnect_failed')
})

test('closing a pending child tab releases its eventual session', async () => {
  await servers.openServer(a)
  connections.connect = async () => 'child'
  const pending = servers.addTerminalTab('a')
  servers.removeTab('a', servers.activeServer.activeTabId)
  await pending
  assert.deepEqual(released, ['child'])
  assert.equal(servers.activeServer.activeTabId, 'overview')
})

test('slow directory requests cannot overwrite newer navigation or revive disposed state', async () => {
  const fm = useFileManagerStore()
  const pending = Promise.withResolvers()
  window.__TAURI_INTERNALS__.invoke = (_, { path }) => path === '/slow' ? pending.promise : Promise.resolve([])
  const slow = fm.navigateTo('a', '/slow')
  const disposed = fm.navigateTo('b', '/slow')
  fm.release('b')
  await fm.navigateTo('a', '/fast')
  pending.resolve([{ name: 'late' }])
  await Promise.all([slow, disposed])
  assert.deepEqual(fm.paths, { a: '/fast' })
  assert.deepEqual(fm.navBack.a, ['/'])
  assert.deepEqual(fm.entries, { a: [] })
  await fm.navigateBack('a')
  assert.equal(fm.paths.a, '/')
  await fm.navigateForward('a')
  assert.equal(fm.paths.a, '/fast')
})

test('terminal output preserves early bytes and split Unicode', () => {
  const bytes = new TextEncoder().encode('你好')
  routeOutput({ session_id: 'term', data: bytes.slice(0, 2) })
  const received = []
  const detach = attachOutput('term', chunk => received.push(...chunk))
  routeOutput({ session_id: 'term', data: bytes.slice(2) })
  detach()
  assert.equal(new TextDecoder().decode(new Uint8Array(received)), '你好')
})

test('CPU uses tick deltas without counting guest twice, and handles counter reset', () => {
  const first = parseMetrics('cpu 5 0 5 80 10 0 0 0 4 0')
  assert.equal(first.cpu, undefined)
  const next = parseMetrics('cpu 20 0 15 140 25 0 0 0 19 0\nmem 256 1024\nswap 0 0\ndisk 10G 4G 40%', first.sample)
  assert.equal(next.cpu, 25)
  assert.deepEqual(next.mem, [256, 1024, 25])
  assert.deepEqual(next.swap, [0, 0, 0])
  assert.deepEqual(next.disk, ['10G', '4G', 40])
  assert.equal(parseMetrics('cpu 1 1 1 1', next.sample).cpu, undefined)
  assert.deepEqual(parseMetrics('available 1024 2048').mem, [1, 2, 50])
})

test('an early disconnect cannot leave a phantom connected tab', async () => {
  connections.connect = async () => {
    servers.setTabStatus('short', 'disconnected')
    return 'short'
  }
  await servers.openServer(a)
  assert.equal(servers.activeServer.tabs[0].status, 'error')
  assert.equal(servers.activeServer.tabs[0].sessionId, null)
})
