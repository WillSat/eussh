<script setup>
import { ref, watch, computed, onMounted, onBeforeUnmount } from 'vue'
import { useFileManagerStore } from '@/stores/useFileManagerStore'
import { useI18n } from '@/composables/useI18n'
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow'
import { Search, List, LayoutGrid, RefreshCw, FolderPlus, CloudUpload, FolderOpen } from '@lucide/vue'
import Modal from '@/components/common/Modal.vue'
import BreadcrumbBar from './BreadcrumbBar.vue'
import FileListView from './FileListView.vue'
import FileIconView from './FileIconView.vue'
import ContextMenu from './ContextMenu.vue'
import RoseSpinner from '@/components/common/RoseSpinner.vue'

const props = defineProps({
  isActive: Boolean,
  sessionId: { type: String, required: true },
})

const fm = useFileManagerStore()
const { t } = useI18n()

const currentDir = computed(() => fm.paths[props.sessionId] || '/')
const query=ref('')
const deletion=ref('')
watch(currentDir,()=>query.value='')
const files = computed(() => (fm.entries[props.sessionId] || []).filter(f=>f.name.toLowerCase().includes(query.value.toLowerCase())))
const loading = computed(() => fm.loading[props.sessionId])
const error = computed(() => fm.errors[props.sessionId])
const sels = computed(() => fm.selections[props.sessionId] || [])
const canBack = computed(() => (fm.navBack[props.sessionId] || []).length > 0)
const canForward = computed(() => (fm.navForward[props.sessionId] || []).length > 0)
const cbNotEmpty = computed(() => {
  const cb = fm.clipboards[props.sessionId]
  return cb && cb.items && cb.items.length > 0
})

// Context menu
const ctx = ref({ visible: false, x: 0, y: 0, entry: null })
const renameTarget = ref(null)
const newFolderPrompt = ref(false)
const newFolderName = ref('')
const chmodPrompt = ref(null)
const chmodMode = ref('')
const renameName = ref('')
const dragOver = ref(false)

// Cleanup references declared at top level so onBeforeUnmount always fires
let disposed = false
let unlistenDrag

onBeforeUnmount(() => {
  disposed = true
  unlistenDrag?.()
  fm.release(props.sessionId)
  window.removeEventListener('resize', hideContextMenu)
})

onMounted(async () => {
  fm.loadDir(props.sessionId, currentDir.value)
  window.addEventListener('resize', hideContextMenu)
  // Drag-drop from local filesystem
  try {
    const webview = getCurrentWebviewWindow()
    unlistenDrag = await webview.onDragDropEvent((event) => {
      if (disposed || !props.isActive || document.querySelector('dialog[open]')) {
        dragOver.value = false
        return
      }
      if (event.payload.type === 'enter') { dragOver.value = true }
      else if (event.payload.type === 'leave') { dragOver.value = false }
      else if (event.payload.type === 'drop') {
        dragOver.value = false
        handleDrop(event.payload.paths || [])
      }
    })
    if (disposed) unlistenDrag()
  } catch (e) {
    console.warn('FileManager: drag-drop registration failed', e)
  }

})

async function handleDrop(paths) {
  const directory = currentDir.value
  for (const path of paths) {
    if (disposed) break
    try {
      await fm.uploadPath(props.sessionId, path, directory)
    } catch (e) {
      console.error('Drop upload failed:', e)
    }
  }
}

function showContextMenu(entry, event) {
  ctx.value = { visible: true, x: event.clientX, y: event.clientY, entry }
}
function hideContextMenu() { ctx.value.visible = false }

async function triggerDownload(name, isDir) {
  try {
    const result = isDir
      ? await fm.downloadDir(props.sessionId, name)
      : await fm.download(props.sessionId, name)
    const blob = new Blob([result.data])
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url; a.download = result.name
    a.click()
    URL.revokeObjectURL(url)
  } catch {}
}

async function onDoubleClick(entry) {
  if (entry.is_dir) {
    await fm.navigateInto(props.sessionId, entry.name)
  } else {
    await triggerDownload(entry.name, false)
  }
}

// Context menu actions — operate on right-clicked entry
function ensureSelected(name) {
  fm.selections[props.sessionId] = [name]
  fm.lastClicked[props.sessionId] = name
}
function ctxOpen() { const e = ctx.value.entry; if (e?.is_dir) { fm.navigateInto(props.sessionId, e.name); hideContextMenu() } }
function ctxDownload() { const e = ctx.value.entry; if (e) { triggerDownload(e.name, e.is_dir); hideContextMenu() } }
function ctxCopy() { const e = ctx.value.entry; if (e) { ensureSelected(e.name); fm.copyItems(props.sessionId); hideContextMenu() } }
function ctxCut() { const e = ctx.value.entry; if (e) { ensureSelected(e.name); fm.cutItems(props.sessionId); hideContextMenu() } }
function ctxPaste() { fm.pasteItems(props.sessionId); hideContextMenu() }
function ctxDuplicate() { const e = ctx.value.entry; if (e) { fm.duplicateItem(props.sessionId, e.name); hideContextMenu() } }
function ctxDelete() { const e = ctx.value.entry; if (e) { deletion.value=e.name; hideContextMenu() } }
function ctxRename() { const e = ctx.value.entry; if (e) { renameTarget.value = e.name; renameName.value = e.name; hideContextMenu() } }
function ctxNewFolder() { newFolderPrompt.value = true; newFolderName.value = ''; hideContextMenu() }
function ctxChmod() { const e = ctx.value.entry; if (e) { chmodPrompt.value = e.name; chmodMode.value = e.perms || '755'; hideContextMenu() } }
async function submitChmod() {
  if (chmodPrompt.value && chmodMode.value) {
    await fm.chmod(props.sessionId, chmodPrompt.value, chmodMode.value)
  }
  chmodPrompt.value = null
}

async function submitRename() {
  if (renameTarget.value && renameName.value && renameName.value !== renameTarget.value) {
    await fm.renameItem(props.sessionId, renameTarget.value, renameName.value)
  }
  renameTarget.value = null
}
async function submitNewFolder() {
  if (newFolderName.value.trim()) {
    await fm.mkdir(props.sessionId, newFolderName.value.trim())
  }
  newFolderPrompt.value = false
}

function remove(){
  ensureSelected(deletion.value)
  fm.deleteItems(props.sessionId)
  deletion.value=''
}
</script>
<template>
  <div class="files h-full flex flex-col bg-[var(--color-bg-primary)] select-none" :class="{ 'ring-2 ring-[var(--color-accent)]': dragOver }">
    <div class="flex items-center py-3 px-4 gap-2">
      <button class="btn" @click="ctxNewFolder"><FolderPlus/>{{t('filemanager.newFolder')}}</button>
      <button class="icon-btn" :title="t('overview.portRefresh')" @click="fm.refresh(sessionId)"><RefreshCw/></button>
      <div class="field ml-auto w-48"><Search/><input v-model="query" type="search" :placeholder="t('ui.filter')"/></div>
      <button class="icon-btn" :title="t('ui.list')" :class="{chosen:fm.viewMode==='list'}" @click="fm.setViewMode('list')"><List/></button>
      <button class="icon-btn" :title="t('ui.grid')" :class="{chosen:fm.viewMode==='icon'}" @click="fm.setViewMode('icon')"><LayoutGrid/></button>
    </div>

    <!-- Breadcrumb -->
    <BreadcrumbBar
      :current-dir="currentDir"
      :can-go-back="canBack"
      :can-go-forward="canForward"
      @navigate="(p) => fm.navigateTo(props.sessionId, p)"
      @back="fm.navigateBack(props.sessionId)"
      @forward="fm.navigateForward(props.sessionId)"
    />

    <!-- Content -->
    <div class="flex-1 overflow-auto relative"
      @contextmenu.prevent="showContextMenu(null, $event)"
      @click="fm.clearSelection(props.sessionId)">
      <div v-if="loading" class="absolute inset-0 flex items-center justify-center bg-[var(--color-bg-primary)]/50 z-10">
        <RoseSpinner :rose-scale="2.0" :text="t('filemanager.loading')" />
      </div>
      <div v-if="error" class="text-sm text-[var(--color-danger)] p-4">{{ error }}</div>
      <div v-if="!loading && files.length === 0 && !error" class="flex items-center justify-center h-full">
        <div class="subtle text-center"><FolderOpen class="mx-auto mb-3" style="width:36px;height:36px"/>{{ t(query?'ui.none':'filemanager.emptyDir') }}</div>
      </div>

      <FileListView v-if="fm.viewMode === 'list' && files.length > 0"
        :files="files" :selections="sels"
        @select="(entry, ev) => fm.handleClick(props.sessionId, entry.name, ev)"
        @double-click="onDoubleClick"
        @context-menu="(entry, ev) => showContextMenu(entry, ev)" />
      <FileIconView v-if="fm.viewMode === 'icon' && files.length > 0"
        :files="files" :selections="sels"
        @select="(entry, ev) => fm.handleClick(props.sessionId, entry.name, ev)"
        @double-click="onDoubleClick"
        @context-menu="(entry, ev) => showContextMenu(entry, ev)" />
    </div>

    <!-- Context Menu -->
    <ContextMenu
      :visible="ctx.visible"
      :x="ctx.x" :y="ctx.y"
      :entry="ctx.entry"
      :clipboard-not-empty="cbNotEmpty"
      @close="hideContextMenu"
      @open="ctxOpen" @download="ctxDownload" @copy="ctxCopy" @cut="ctxCut"
      @paste="ctxPaste" @duplicate="ctxDuplicate" @rename="ctxRename"
      @delete="ctxDelete" @new-folder="ctxNewFolder" @chmod="ctxChmod"
    />

    <div class="subtle flex gap-2 items-center px-4 py-2 border-t border-[var(--color-divider)]"><CloudUpload/>{{t('ui.drop')}}</div>
    <Modal v-if="deletion" visible :title="t('ui.delete',{name:deletion})" @close="deletion=''">
      <p class="subtle">{{t('ui.irreversible')}}</p>
      <div class="flex justify-end gap-2 mt-5"><button class="btn" @click="deletion=''">{{t('connection.cancel')}}</button><button class="btn danger" @click="remove">{{t('connection.delete')}}</button></div>
    </Modal>
    <Modal v-if="renameTarget" visible :title="t('filemanager.renamePrompt',{name:renameTarget})" @close="renameTarget=null">
      <form @submit.prevent="submitRename"><div class="field"><input autofocus required v-model="renameName" pattern="[^/]+"></div><button class="btn primary">{{t('filemanager.rename')}}</button></form>
    </Modal>
    <Modal v-if="newFolderPrompt" visible :title="t('filemanager.newFolder')" @close="newFolderPrompt=false">
      <form @submit.prevent="submitNewFolder"><div class="field"><input autofocus required v-model="newFolderName" pattern="[^/]+"></div><button class="btn primary">{{t('filemanager.create')}}</button></form>
    </Modal>
    <Modal v-if="chmodPrompt" visible :title="t('filemanager.permissionsFor',{name:chmodPrompt})" @close="chmodPrompt=null">
      <form @submit.prevent="submitChmod"><div class="field"><input autofocus required v-model="chmodMode" pattern="[0-7]{3,4}"></div><button class="btn primary">{{t('filemanager.apply')}}</button></form>
      <p class="subtle mt-2">{{t('filemanager.chmodHint')}}</p>
    </Modal>
  </div>
</template>
<style scoped>
form{display:flex;gap:10px}
form .field{flex:1}
.files{container-type:inline-size}
.files :deep(td){height:39px;border-bottom:1px solid var(--color-divider);font-size:12px;white-space:nowrap}
.files :deep(th){background:var(--color-bg-secondary);height:34px;position:sticky;top:0;z-index:1}
.files :deep(td:first-child){font-size:13px}
@container(max-width:690px){.files :deep(tr>*:nth-child(3)),.files :deep(tr>*:nth-child(4)){display:none}}
</style>
