<script setup>
import {computed,ref,toRef,onMounted,onBeforeUnmount,watch} from 'vue'
import {Cpu, MemoryStick, HardDrive, ArrowLeftRight, Terminal, Folder, RefreshCw, Copy, Check, Globe2, Activity, Network} from '@lucide/vue'
import {useServerData} from '@/composables/useServerData'
import {useServerStore} from '@/stores/useServerStore'
import {useI18n} from '@/composables/useI18n'
import {useToast} from '@/composables/useToast'
import {invoke} from '@/utils/ipc'
import * as echarts from 'echarts/core'
import { ScatterChart } from 'echarts/charts'
import { GeoComponent } from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'

echarts.use([ScatterChart,GeoComponent,CanvasRenderer])
const props=defineProps({serverId:String,sessionId:String,host:String})
const {t}=useI18n()
const servers=useServerStore()
const server=computed(()=>servers.servers.find(s=>s.id===props.serverId))
const {
  hostname,osInfo,kernelVer,uptime,timezone,cpuCores,cpuPercent,
  memoryUsedMib,memoryTotalMib,memoryPercent,swapUsedMib,swapTotalMib,swapPercent,
  diskTotal,diskUsed,diskPercent,allIps,geoLocation,portList,portLoading,portError,fetchPorts,
  staticLoading,dataStale,refreshStatic
}=useServerData(toRef(props,'sessionId'))
const mib=n=>n>=1024?(n/1024).toFixed(1)+' GiB':n+' MiB'
const usage=(a,b)=>b==null?'—':b?mib(a)+' / '+mib(b):t('overview.none')
const metrics=computed(()=>[
  [Cpu,'cpu',cpuPercent.value,cpuCores.value?cpuCores.value+' '+t('overview.cores'):'—','var(--color-accent)'],
  [MemoryStick,'memory',memoryPercent.value,usage(memoryUsedMib.value,memoryTotalMib.value),'#11a887'],
  [HardDrive,'storage',diskPercent.value,diskTotal.value?diskUsed.value+' / '+diskTotal.value:'—','#9260dc'],
  [ArrowLeftRight,'swap',swapPercent.value,usage(swapUsedMib.value,swapTotalMib.value),'#e59437'],
])
const details=computed(()=>[['ui.os',osInfo.value],['ui.kernel',kernelVer.value],['overview.uptime',uptime.value],['overview.timezone',timezone.value],['overview.latency',server.value?.latency!=null?server.value.latency+' ms':null]])
const copied=ref('')
let timer
async function copy(ip){
  try{
    await invoke('clipboard_write',{text:ip})
    copied.value=ip
    clearTimeout(timer)
    timer=setTimeout(()=>copied.value='',1500)
  }catch(e){useToast().error(String(e))}
}
const map=ref()
let chart,observer
function renderMap(){
  const point=geoLocation.value
  if(!chart)return
  const css=getComputedStyle(map.value)
  chart.setOption({
    geo:{map:'world',silent:true,top:5,bottom:2,left:0,right:0,itemStyle:{areaColor:css.getPropertyValue('--color-bg-tertiary'),borderWidth:0}},
    series:[{type:'scatter',coordinateSystem:'geo',symbolSize:10,itemStyle:{color:css.getPropertyValue('--color-accent')},data:point?[[point.lng,point.lat]]:[]}]
  })
}
let colors
onMounted(async()=>{
  fetchPorts()
  try{
    if(!echarts.getMap('world'))echarts.registerMap('world',await (await fetch('/world.json')).json())
    if(!map.value)return
    chart=echarts.init(map.value)
    renderMap()
    observer=new ResizeObserver(()=>chart.resize())
    observer.observe(map.value)
    colors=new MutationObserver(renderMap)
    colors.observe(document.documentElement,{attributes:true,attributeFilter:['class','style']})
  }catch{chart?.dispose();chart=null}
})
watch(geoLocation,renderMap)
onBeforeUnmount(()=>{clearTimeout(timer);colors?.disconnect();observer?.disconnect();chart?.dispose()})
</script>
<template>
  <div class="overview h-full overflow-auto">
    <div class="page">
      <header class="flex items-center gap-2 flex-wrap">
        <div class="mr-auto min-w-0">
          <h2 class="truncate">{{hostname||host}}</h2>
          <span class="subtle">{{osInfo||host}}</span>
        </div>
        <button class="icon-btn" :disabled="staticLoading" :title="t('overview.refreshStatic')" @click="refreshStatic"><RefreshCw :class="{'animate-spin':staticLoading}"/></button>
        <button class="btn" @click="servers.addFileManagerTab(serverId)"><Folder/>{{t('overview.fileManager')}}</button>
        <button class="btn primary" @click="servers.addTerminalTab(serverId)"><Terminal/>{{t('overview.openTerminal')}}</button>
      </header>
      <p v-if="dataStale" class="text-amber-600">{{t('overview.dataStale')}}</p>
      <div class="metrics">
        <section class="surface" v-for="[icon,key,value,label,color] in metrics" :key="key" :style="{'--metric':color}">
          <h3><component :is="icon"/>{{t('overview.'+key)}}</h3>
          <strong>{{value==null?'—':value+'%'}}</strong>
          <div class="track"><i :style="{width:Math.min(100,value||0)+'%'}"/></div>
          <span class="subtle">{{label}}</span>
        </section>
      </div>
      <div class="details">
        <section class="surface">
          <h3><Activity/>{{t('ui.system')}}</h3>
          <dl><template v-for="[key,value] in details" :key="key"><dt>{{t(key)}}</dt><dd>{{value||'—'}}</dd></template></dl>
        </section>
        <section class="surface">
          <h3><Globe2/>{{t('overview.location')}}</h3>
          <div class="subtle mt-1">{{geoLocation?.label||t('overview.locationUnavailable')}}</div>
          <div ref="map" class="h-32 w-full"/>
        </section>
      </div>
      <section class="surface">
        <h3><Network/>{{t('ui.addresses')}}</h3>
        <div class="flex flex-wrap gap-2 mt-3">
          <button v-for="ip in new Set([host,...allIps])" :key="ip" class="btn font-mono text-xs" @click="copy(ip)" :title="t('overview.copy')">{{ip}}<Check v-if="copied===ip"/><Copy v-else/></button>
        </div>
      </section>
      <section class="surface">
        <h3>{{t('overview.ports')}}<button class="icon-btn ml-auto" @click="fetchPorts" :disabled="portLoading" :title="t('overview.portRefresh')"><RefreshCw :class="{'animate-spin':portLoading}"/></button></h3>
        <table v-if="portList.length" class="w-full text-left text-xs"><thead><tr><th v-for="key in ['port','portAddress','portPid','portProcess']" :key="key">{{t('overview.'+key)}}</th></tr></thead>
          <tbody><tr v-for="(p,i) in portList" :key="i"><td>{{p.port}}</td><td>{{p.address}}</td><td>{{p.pid||'—'}}</td><td>{{p.process||'—'}}</td></tr></tbody>
        </table>
        <p v-else class="subtle">{{t(portLoading?'overview.loading':portError?'overview.portNoData':'overview.none')}}</p>
      </section>
    </div>
  </div>
</template>
<style scoped>
.overview{background:var(--color-bg-secondary);container-type:inline-size}
.page{display:grid;gap:16px;padding:clamp(16px,3cqw,32px);grid-template-columns:minmax(0,1fr)}
section{padding:17px;min-width:0;overflow:auto}
.metrics,.details{display:grid;gap:13px;grid-template-columns:repeat(4,minmax(0,1fr))}
.details{grid-template-columns:repeat(2,minmax(0,1fr))}
h3{display:flex;align-items:center;gap:8px}
h3 svg{color:var(--metric,var(--ink-accent))}
.metrics h3{font-size:13px;color:var(--color-text-secondary)}
strong{display:block;font-size:26px;letter-spacing:-1px;margin:7px 0;font-weight:600}
.track{height:5px;border-radius:5px;background:var(--color-bg-tertiary);margin-bottom:9px}
.track i{display:block;background:var(--metric);height:100%;border-radius:inherit;transition:width .4s}
dl{display:grid;grid-template-columns:auto 1fr;gap:12px;margin-top:17px;font-size:12px}
dt,th{color:var(--color-text-tertiary);font-weight:500}dd{text-align:right;overflow-wrap:anywhere}
td,th{padding:9px;border-bottom:1px solid var(--color-divider)}
@container(max-width:670px){.metrics{grid-template-columns:repeat(2,1fr)}.details{grid-template-columns:1fr}}
</style>
