import { useSettingsStore } from '@/stores/useSettingsStore'
import { watch,onBeforeUnmount } from 'vue'

export function useTheme() {
  const settings = useSettingsStore()

  const scheme=window.matchMedia('(prefers-color-scheme: dark)')
  function change(event) {
    settings.systemDark=event.matches
    if(settings.theme==='system') settings.applyTheme()
  }
  onBeforeUnmount(()=>scheme.removeEventListener('change',change))
  function init() {
    settings.applyTheme()

    // Listen for system theme changes
    scheme.addEventListener('change',change)
  }

  function toggle() {
    const next = { light: 'dark', dark: 'system', system: 'light' }
    settings.setTheme(next[settings.theme])
  }

  watch(() => settings.theme, () => settings.applyTheme())

  return { init, toggle, isDark: settings.isDark }
}
