import { ref, shallowRef, onBeforeUnmount, watch } from 'vue'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { WebLinksAddon } from '@xterm/addon-web-links'
import { WebglAddon } from '@xterm/addon-webgl'
import { invoke } from '@/utils/ipc'
import { attachOutput } from '@/utils/terminalOutput'
import { getTerminalTheme } from '@/utils/theme'
import { useSettingsStore } from '@/stores/useSettingsStore'
import '@xterm/xterm/css/xterm.css'

const encoder = new TextEncoder()

export function useXterm(sessionId, options = {}) {
  const {
    writeCmd = 'terminal_write',
    resizeCmd = 'terminal_resize',
    isActive = ref(true),
  } = options
  const settings = useSettingsStore()
  const term = shallowRef(null)
  const containerRef = ref(null)
  const fitAddon = new FitAddon()
  let observer
  let lastSize

  function fit() {
    if (!term.value || !containerRef.value?.clientWidth) return
    fitAddon.fit()
    const { cols, rows } = term.value
    const id = sessionId.value
    if (!id || !cols || !rows) return
    const size = `${id}/${cols}/${rows}`
    if (size === lastSize) return
    lastSize = size
    invoke(resizeCmd, { sessionId: id, cols, rows }).catch(() => {
      if (lastSize === size) lastSize = null
    })
  }

  watch([sessionId, term], ([id, terminal], _, cleanup) => {
    if (!id || !terminal) return
    // xterm decodes UTF-8 incrementally, including characters split across packets.
    cleanup(attachOutput(id, bytes => terminal.write(bytes)))
    fit()
  }, { flush: 'post' })

  async function refitAndFocus() {
    await new Promise(resolve => requestAnimationFrame(resolve))
    fit()
    if (isActive.value) term.value?.focus()
  }

  watch(() => [settings.fontFamily,settings.fontSize,settings.cursorStyle,settings.terminalColorPreset], () => {
    if (!term.value) return
    term.value.options = {
      fontFamily: settings.fontFamily,
      fontSize: settings.fontSize,
      cursorStyle: settings.cursorStyle,
      theme: getTerminalTheme(settings.terminalColorPreset),
    }
    fit()
  })

  async function init() {
    const el = containerRef.value
    if (!el || term.value) return
    const terminal = new Terminal({
      fontFamily: settings.fontFamily,
      fontSize: settings.fontSize,
      cursorBlink: true,
      cursorStyle: settings.cursorStyle,
      theme: getTerminalTheme(settings.terminalColorPreset),
      scrollback: settings.scrollback,
      allowProposedApi: true,
    })
    terminal.loadAddon(fitAddon)
    terminal.loadAddon(new WebLinksAddon())
    terminal.open(el)
    try {
      const webgl = new WebglAddon()
      webgl.onContextLoss(() => webgl.dispose())
      terminal.loadAddon(webgl)
    } catch { /* xterm keeps its default renderer */ }
    terminal.onData(data => {
      const id = sessionId.value
      if (id) invoke(writeCmd, { sessionId: id, data: Array.from(encoder.encode(data)) }).catch(() => {})
    })
    term.value = terminal
    observer = new ResizeObserver(fit)
    observer.observe(el)
    await refitAndFocus()
  }

  function destroy() {
    observer?.disconnect()
    term.value?.dispose()
    term.value = null
  }

  onBeforeUnmount(destroy)
  return { term, containerRef, init, refitAndFocus, getSelection: () => term.value?.getSelection() || '', destroy }
}
