import { defineStore } from 'pinia'
import { invoke } from '@/utils/ipc'
import { useLogger } from '@/composables/useLogger'
import { useToast } from '@/composables/useToast'

const log = useLogger('FileManager')
function reportError(message, error) {
  log.warn(message, String(error))
  useToast().error(String(error))
}

export const useFileManagerStore = defineStore('filemanager', {
  state: () => ({
    paths: {},
    entries: {},
    loading: {},
    errors: {},
    selections: {},
    clipboards: {},
    navBack: {},
    navForward: {},
    viewMode: 'list',
    lastClicked: {},
  }),

  actions: {
    // --- UI helpers ---
    setViewMode(mode) { this.viewMode = mode },

    // --- State helpers ---
    _path(sid) { return this.paths[sid] || '/' },
    _files(sid) { return this.entries[sid] || [] },
    _sels(sid) { return this.selections[sid] || [] },

    release(sid) {
      for (const key of ['paths', 'entries', 'loading', 'errors', 'selections', 'clipboards', 'navBack', 'navForward', 'lastClicked']) {
        delete this[key][sid]
      }
    },

    async loadDir(sid, path, direction = 'refresh') {
      const request = Symbol()
      this.loading[sid] = request
      this.errors[sid] = null
      try {
        const files = await invoke('file_list', { sessionId: sid, path })
        if (this.loading[sid] !== request) return
        const current = this._path(sid)
        if (direction !== 'refresh' && current !== path) {
          const back = this.navBack[sid] ??= []
          const forward = this.navForward[sid] ??= []
          if (direction === 'back') {
            back.pop()
            forward.push(current)
          } else {
            back.push(current)
            if (direction === 'forward') forward.pop()
            else forward.length = 0
          }
        }
        this.paths[sid] = path
        this.entries[sid] = files
        this.selections[sid] = []
        this.lastClicked[sid] = null
      } catch (e) {
        if (this.loading[sid] === request) this.errors[sid] = e?.message || String(e)
      } finally {
        if (this.loading[sid] === request) this.loading[sid] = false
      }
    },

    refresh(sid) {
      if (sid in this.loading && !this.loading[sid]) return this.loadDir(sid, this._path(sid))
    },

    navigateInto(sid, dirName) {
      const current = this._path(sid)
      return this.navigateTo(sid, current === '/' ? '/' + dirName : current + '/' + dirName)
    },

    navigateBack(sid) {
      const path = this.navBack[sid]?.at(-1)
      if (path) return this.loadDir(sid, path, 'back')
    },

    navigateForward(sid) {
      const path = this.navForward[sid]?.at(-1)
      if (path) return this.loadDir(sid, path, 'forward')
    },

    navigateTo(sid, path) {
      if (path !== this._path(sid)) return this.loadDir(sid, path, 'navigate')
    },

    // --- Selection ---
    handleClick(sid, entryName, _event) {
      this.selections[sid] = [entryName]
    },

    clearSelection(sid) {
      this.selections[sid] = []
      this.lastClicked[sid] = null
    },

    // --- Clipboard ---
    copyItems(sid) {
      const sels = this._sels(sid)
      if (sels.length === 0) return
      this.clipboards[sid] = { sourceDir: this._path(sid), items: [...sels], operation: 'copy' }
    },

    cutItems(sid) {
      const sels = this._sels(sid)
      if (sels.length === 0) return
      this.clipboards[sid] = { sourceDir: this._path(sid), items: [...sels], operation: 'cut' }
    },

    async pasteItems(sid) {
      const cb = this.clipboards[sid]
      if (!cb || cb.items.length === 0) return
      const destDir = this._path(sid)
      for (const item of cb.items) {
        const src = cb.sourceDir === '/' ? '/' + item : cb.sourceDir + '/' + item
        const dst = destDir === '/' ? '/' + item : destDir + '/' + item
        try {
          if (cb.operation === 'cut') {
            await invoke('file_rename', { sessionId: sid, oldPath: src, newPath: dst })
          } else {
            await invoke('file_copy', { sessionId: sid, src, dst })
          }
        } catch (e) { reportError('paste', e) }
      }
      if (cb.operation === 'cut') { this.clipboards[sid] = null }
      await this.refresh(sid)
    },

    async duplicateItem(sid, name) {
      const dir = this._path(sid)
      const src = dir === '/' ? '/' + name : dir + '/' + name
      const dotIdx = name.lastIndexOf('.')
      const base = dotIdx > 0 ? name.slice(0, dotIdx) : name
      const ext = dotIdx > 0 ? name.slice(dotIdx) : ''
      let n = 1, newName
      const files = this._files(sid)
      do { newName = `${base} (${n})${ext}`; n++ }
      while (files.some(f => f.name === newName))
      const dst = dir === '/' ? '/' + newName : dir + '/' + newName
      try { await invoke('file_copy', { sessionId: sid, src, dst }) } catch (e) { reportError('dup', e) }
      await this.refresh(sid)
    },

    async renameItem(sid, oldName, newName) {
      const dir = this._path(sid)
      const src = dir === '/' ? '/' + oldName : dir + '/' + oldName
      const dst = dir === '/' ? '/' + newName : dir + '/' + newName
      try { await invoke('file_rename', { sessionId: sid, oldPath: src, newPath: dst }) } catch (e) { reportError('rename', e) }
      await this.refresh(sid)
    },

    async deleteItems(sid) {
      const sels = this._sels(sid)
      if (sels.length === 0) return
      const files = this._files(sid)
      for (const name of sels) {
        const entry = files.find(f => f.name === name)
        const path = this._path(sid) === '/' ? '/' + name : this._path(sid) + '/' + name
        try { await invoke('file_remove', { sessionId: sid, path, isDir: entry?.is_dir || false }) } catch (e) { reportError('remove', e) }
      }
      await this.refresh(sid)
    },

    async mkdir(sid, name) {
      const path = this._path(sid) === '/' ? '/' + name : this._path(sid) + '/' + name
      try { await invoke('file_mkdir', { sessionId: sid, path }) } catch (e) { reportError('mkdir', e) }
      await this.refresh(sid)
    },

    // --- Download/Upload ---
    async download(sid, remoteName) {
      const dir = this._path(sid)
      const remotePath = dir === '/' ? '/' + remoteName : dir + '/' + remoteName
      log.debug('download', remotePath)
      try {
        const data = await invoke('file_read', { sessionId: sid, remotePath })
        return { name: remoteName, data: new Uint8Array(data) }
      } catch (e) {
        reportError('download', e)
        throw e
      }
    },

    async upload(sid, fileName, data) {
      const dir = this._path(sid)
      const remotePath = dir === '/' ? '/' + fileName : dir + '/' + fileName
      log.debug('upload', remotePath)
      try {
        await invoke('file_write', { sessionId: sid, remotePath, data: Array.from(data) })
        await this.refresh(sid)
      } catch (e) {
        reportError('upload', e)
        throw e
      }
    },

    async downloadDir(sid, remoteName) {
      const dir = this._path(sid)
      const remotePath = dir === '/' ? '/' + remoteName : dir + '/' + remoteName
      log.debug('downloadDir', remotePath)
      try {
        const data = await invoke('file_download_dir', { sessionId: sid, remotePath })
        return { name: remoteName + '.tar.gz', data: new Uint8Array(data) }
      } catch (e) {
        reportError('downloadDir', e)
        throw e
      }
    },

    async chmod(sid, name, mode) {
      const dir = this._path(sid)
      const path = dir === '/' ? '/' + name : dir + '/' + name
      try { await invoke('file_chmod', { sessionId: sid, path, mode }) } catch (e) { reportError('chmod', e) }
      await this.refresh(sid)
    },

    async uploadPath(sid, localPath, dir = this._path(sid)) {
      log.debug('uploadPath', { localPath, dir })
      try {
        await invoke('file_upload_path', { sessionId: sid, localPath, remoteDir: dir })
        await this.refresh(sid)
      } catch (e) {
        reportError('uploadPath', e)
        throw e
      }
    },
  },
})
