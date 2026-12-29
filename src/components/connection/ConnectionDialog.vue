<script setup>
import { ref, reactive, watch } from 'vue'
import {Eye,EyeOff,KeyRound,Lock,Trash2} from '@lucide/vue'
import Modal from '../common/Modal.vue'
import { useI18n } from '@/composables/useI18n'

const { t } = useI18n()

const props = defineProps({
  visible: { type: Boolean, default: false },
  connection: { type: Object, default: null },
  busy:Boolean,
  failure:String,
  showDelete: { type: Boolean, default: false },
})

const emit = defineEmits(['close', 'saved', 'delete'])

const form = reactive({
  name: '',
  host: '',
  port: 22,
  username: '',
  authMethod: 'password',
  password: '',
  privateKeyPath: '',
  passphrase: '',
  keepaliveSeconds: null,
  reconnectEnabled: true,
  reconnectMaxAttempts: 5,
})

const errors = ref({})
const reveal = ref(false)
const deleting = ref(false)

watch(() => props.connection, (conn) => {
  if (conn) {
    Object.assign(form, {
      name: conn.name || '',
      host: conn.host || '',
      port: conn.port || 22,
      username: conn.username || '',
      authMethod: conn.auth_method?.type || 'password',
      password: conn.auth_method?.type === 'password' ? (conn.auth_method.value?.password || '') : '',
      privateKeyPath: conn.auth_method?.type === 'private_key' ? (conn.auth_method.value?.private_key_path || '') : '',
      passphrase: conn.auth_method?.type === 'private_key' ? (conn.auth_method.value?.passphrase || '') : '',
      keepaliveSeconds: conn.keepalive_seconds || null,
      reconnectEnabled: conn.reconnect_enabled !== undefined ? conn.reconnect_enabled : true,
      reconnectMaxAttempts: conn.reconnect_max_attempts || 5,
    })
    errors.value = {}
  } else {
    Object.assign(form, {
      name: '', host: '', port: 22, username: '',
      authMethod: 'password', password: '', privateKeyPath: '',
      passphrase: '', keepaliveSeconds: null,
      reconnectEnabled: true, reconnectMaxAttempts: 5,
    })
  }
}, { immediate: true })

function validate() {
  const e = {}
  if (!form.name.trim()) e.name = t('connection.nameRequired')
  if (!form.host.trim()) e.host = t('connection.hostRequired')
  if (!form.port || form.port < 1 || form.port > 65535) e.port = t('connection.portInvalid')
  if (!form.username.trim()) e.username = t('connection.userRequired')
  if (form.authMethod === 'password' && !form.password) e.password = t('connection.pwRequired')
  if (form.authMethod === 'private_key' && !form.privateKeyPath.trim()) e.privateKeyPath = t('connection.keyRequired')
  errors.value = e
  return Object.keys(e).length === 0
}

function onSubmit(open) {
  if (!validate()) return

  const id = props.connection?.id || ''
  const authMethod = form.authMethod === 'password'
    ? { type: 'password', value: { password: form.password } }
    : { type: 'private_key', value: { private_key_path: form.privateKeyPath, passphrase: form.passphrase || null } }

  emit('saved', {
    id,
    name: form.name.trim(),
    host: form.host.trim(),
    port: Number(form.port),
    username: form.username.trim(),
    auth_method: authMethod,
    group: props.connection?.group ?? null,
    nickname: props.connection?.nickname ?? null,
    keepalive_seconds: form.keepaliveSeconds || null,
    reconnect_enabled: form.reconnectEnabled,
    reconnect_max_attempts: form.reconnectEnabled ? form.reconnectMaxAttempts : null,
    last_connected: props.connection?.last_connected || null,
  }, open)
}
</script>

<template>
  <Modal :visible="visible" :title="t(connection?.id?'connection.editTitle':'connection.newTitle')" @close="!busy && emit('close')">
    <p v-if="failure" role="alert" class="mb-3 break-all text-[var(--color-danger)]">{{failure}}</p>
    <template v-if="deleting">
      <h3 class="text-base font-medium break-all">{{t('ui.delete',{name:connection.name})}}</h3>
      <p class="subtle mt-2">{{t('ui.irreversible')}}</p>
      <footer><button class="btn" @click="deleting=false">{{t('connection.cancel')}}</button><button class="btn danger" @click="emit('delete',connection.id)">{{t('connection.delete')}}</button></footer>
    </template>
    <form v-else @submit.prevent="onSubmit($event.submitter?.value==='open')">
      <label>{{t('connection.name')}}<span class="field"><input autofocus v-model="form.name" placeholder="Production"></span><small>{{errors.name}}</small></label>
      <div class="flex gap-3">
        <label class="flex-1">{{t('connection.host')}}<span class="field"><input v-model="form.host" placeholder="192.0.2.1"></span><small>{{errors.host}}</small></label>
        <label class="w-24">{{t('connection.port')}}<span class="field"><input type="number" v-model.number="form.port" min="1" max="65535"></span><small>{{errors.port}}</small></label>
      </div>
      <label>{{t('connection.username')}}<span class="field"><input v-model="form.username" placeholder="root"></span><small>{{errors.username}}</small></label>
      <div class="modes">
        <button v-for="m in ['password','private_key']" :key="m" type="button" :aria-pressed="form.authMethod===m" @click="form.authMethod=m"><component :is="m==='password'?Lock:KeyRound"/>{{t(m==='password'?'connection.password':'connection.privateKey')}}</button>
      </div>
      <label v-if="form.authMethod==='password'">{{t('connection.password')}}
        <span class="field"><input v-model="form.password" :type="reveal?'text':'password'" autocomplete="new-password">
          <button type="button" :title="t(reveal?'ui.hide':'ui.reveal')" @click="reveal=!reveal"><EyeOff v-if="reveal"/><Eye v-else/></button>
        </span><small>{{errors.password}}</small>
      </label>
      <template v-else>
        <label>{{t('connection.keyPath')}}<span class="field"><input v-model="form.privateKeyPath" placeholder="/home/user/.ssh/id_ed25519"></span><small>{{errors.privateKeyPath}}</small></label>
        <label>{{t('connection.passphrase')}}<span class="field"><input v-model="form.passphrase" type="password"></span></label>
      </template>
      <details><summary>{{t('ui.advanced')}}</summary>
        <label>{{t('connection.keepalive')}} (s)<input v-model.number="form.keepaliveSeconds" type="number" min="0" max="3600" placeholder="0"></label>
        <label>{{t('connection.reconnect')}}<input type="checkbox" v-model="form.reconnectEnabled"></label>
        <label v-if="form.reconnectEnabled">{{t('connection.reconnectMax')}}<input v-model.number="form.reconnectMaxAttempts" type="number" min="1" max="20" required></label>
      </details>
      <footer>
        <button v-if="showDelete" type="button" class="icon-btn mr-auto" :title="t('connection.delete')" @click="deleting=true"><Trash2/></button>
        <button type="button" class="btn" :disabled="busy" @click="emit('close')">{{t('connection.cancel')}}</button>
        <button :disabled="busy" class="btn" :class="{primary:connection}">{{t('connection.save')}}</button>
        <button v-if="!connection" :disabled="busy" class="btn primary" value="open">{{t('ui.saveConnect')}}</button>
      </footer>
    </form>
  </Modal>
</template>
<style scoped>
form{display:grid;gap:14px}
label{display:block;min-width:0;font-weight:500;color:var(--color-text-secondary)}
.field{margin-top:5px;height:37px}
small,footer .icon-btn{color:var(--color-danger)}
.modes{display:flex;gap:4px;background:var(--color-bg-secondary);border-radius:9px;padding:4px}
.modes button{flex:1;display:flex;justify-content:center;align-items:center;gap:7px;border-radius:6px;height:32px}
.modes [aria-pressed=true]{color:var(--ink-accent);background:var(--color-bg-primary);box-shadow:var(--shadow-sm)}
summary{cursor:pointer;color:var(--color-text-secondary)}
details label,footer{display:flex;align-items:center;justify-content:space-between;margin-top:12px}
details input[type=number]{background:var(--color-bg-secondary);padding:5px;border-radius:6px;width:74px}
footer{gap:8px;justify-content:flex-end;border-top:1px solid var(--color-divider);padding-top:16px}
</style>
