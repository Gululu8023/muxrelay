<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, UPagination, USegmented, USelect, USwitch } from '@/ui'
import { LocateFixed } from '@lucide/vue'
import { createProxy, getProxies, getProxy, probeProxy, testProxy, updateProxy } from '@/api/modules/proxies'
import type { OutboundProxyRecord, ProxyBatchResult } from '@/api/modules/proxies'
import { useToast } from '@/composables/useToast'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import { connectionFields, parseConnection, protocols } from './connection'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import type { ProxyProtocol } from './connection'

const props = defineProps<{ open: boolean, proxy: OutboundProxyRecord | null }>()
const emit = defineEmits<{ close: [], saved: [], testCreated: [records: OutboundProxyRecord[]] }>()
const toast = useToast()
const mode = ref<'single' | 'batch'>('single')
const current = ref<OutboundProxyRecord | null>(null)
const f = ref({ name: '', protocol: 'http' as ProxyProtocol, host: '', port: '', username: '', password: '', clearAuth: false, wsLimit: '', autoLocation: false, locationOn: false, country: '', region: '', city: '', tz: '' })
const error = ref('')
const busy = ref(false)
const detecting = ref(false)
const batchText = ref('')
const batchProtocol = ref<ProxyProtocol>('http')
const prefix = ref('')
const testAfter = ref(true)
type BatchRow = { line: number, status: 'succeeded' | 'failed' | 'skipped' | 'unknown', message: string }
const batchResults = ref<BatchRow[]>([])
const blocked = ref(false), checking = ref(false), checked = ref(false), conflict = ref(false)
const checkingTest = ref(false)
const latest = ref<OutboundProxyRecord | null>(null)
const checkPage = ref(1), checkSearch = ref('')
const checkedRecords = ref<Awaited<ReturnType<typeof getProxies>> | null>(null)
let controller = new AbortController()
const requestOptions = () => ({ signal: controller.signal, silent: true })
const cancelled = (cause: unknown) => controller.signal.aborted || (cause instanceof ApiError && cause.kind === 'cancelled')
const uncertain = (cause: unknown) => !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408)
onScopeDispose(() => { controller.abort(); f.value.password = ''; f.value.username = ''; batchText.value = '' })
function apply(p: OutboundProxyRecord | null) {
  current.value = p
  f.value = { name: p?.name ?? '', ...(p ? connectionFields(p.endpoint) : { protocol: 'http' as const, host: '', port: '' }), username: '', password: '', clearAuth: false,
    wsLimit: p?.maxWebsocketConnections ? String(p.maxWebsocketConnections) : '', autoLocation: p?.autoLocation ?? false,
    locationOn: !!p?.location, country: p?.location?.country ?? '', region: p?.location?.region ?? '', city: p?.location?.city ?? '', tz: p?.location?.timezone ?? '' }
}
// 冲突或结果未知时自动读取：编辑读取最新版本，新建按提交时的名称查找已存在的记录；说明只由视图顶部给出。
// 单个模式切换为冲突视图；批量模式保留逐行结果，冲突面板显示在其上方。
const conflictView = computed(() => blocked.value && mode.value === 'single')
watch(blocked, value => { if (value) { error.value = ''; void checkLatest() } })
async function checkLatest() {
  if (locked.value) return
  checking.value = true; checked.value = false; latest.value = null; checkedRecords.value = null; error.value = ''
  const signal = controller.signal
  try {
    if (current.value) {
      const record = await getProxy(current.value.id, requestOptions())
      if (signal.aborted) return
      // 地址重复、导入占用和版本过期共用 409。保存被拒且版本未变时保留原表单，探测和未知结果仍须核对。
      if (conflict.value && !checkingTest.value && record.revision === current.value.revision) {
        blocked.value = false; conflict.value = false; error.value = t('console.proxy.updateConflict')
        return
      }
      latest.value = record
    } else {
      const records = await getProxies({ page: checkPage.value, pageSize: 10, search: checkSearch.value.trim() || undefined }, requestOptions())
      if (signal.aborted) return
      checkedRecords.value = records
    }
    checked.value = true
  } catch (cause) {
    if (!signal.aborted && !cancelled(cause)) error.value = cause instanceof ApiError && cause.status === 404 ? t('console.proxy.notFound') : operationError(cause)
  }
  finally { if (!signal.aborted) checking.value = false }
}
// 地址整体核对，禁止混合不同代理的协议、主机和端口。仅从 URL 提取公开部分。
function publicEndpoint(url: string) {
  const { protocol, host, port } = connectionFields(url)
  return protocol + '://' + host + ':' + port
}
function fields(p: OutboundProxyRecord) {
  const location = p.location
  return { name: p.name, endpoint: publicEndpoint(p.endpoint), wsLimit: p.maxWebsocketConnections, autoLocation: p.autoLocation,
    location: location && { country: location.country, region: location.region, city: location.city, timezone: location.timezone } }
}
const draftLocation = computed(() => f.value.locationOn ? { country: f.value.country.toUpperCase(), region: f.value.region.trim(), city: f.value.city.trim(), timezone: f.value.tz.trim() } : null)
const draftView = computed(() => ({ name: f.value.name.trim(), endpoint: publicEndpoint(connection()!.href), wsLimit: Number(f.value.wsLimit), autoLocation: f.value.autoLocation, location: draftLocation.value }))
const merged = computed(() => current.value && latest.value ? mergeConfig(fields(current.value), draftView.value, fields(latest.value)) : null)
const changeAuth = computed(() => f.value.clearAuth ? !!latest.value?.hasAuthentication : !!f.value.username || !!f.value.password)
const canKeep = computed(() => latest.value && (checkingTest.value || changeAuth.value || !sameConfig(merged.value, fields(latest.value))))
// 读到最新版本后已没有可保留的差异（含待提交的认证信息与测试），底栏只给一个完成按钮
const resolved = computed(() => !!latest.value && !canKeep.value)
const confirmAddress = computed(() => merged.value && latest.value && !f.value.clearAuth && (changeAuth.value
  ? merged.value.endpoint !== draftView.value.endpoint
  : latest.value.hasAuthentication && merged.value.endpoint !== fields(latest.value).endpoint))
// 测试结果核对只恢复表单；合并会改变认证目标时也须先核对地址，再单独保存。
const submitOnKeep = computed(() => !!canKeep.value && !checkingTest.value && !confirmAddress.value)
const compareLabels = computed(() => ({ name: t('console.proxy.v301c2350f4'), endpoint: t('console.proxy.host'), wsLimit: t('console.proxy.v7d53662e00'), autoLocation: t('console.proxy.autoLocation') }))
async function reconcile(keep: boolean) {
  if (!checked.value || locked.value) return
  const submit = keep && submitOnKeep.value
  // 编辑时使用最新版本即放弃草稿，本身就是确认：直接关闭并让列表刷新到最新版本，不再回到表单。
  if (current.value) {
    if (!latest.value || !merged.value) return
    if (!keep) { emit('saved'); emit('close'); return }
    if (!canKeep.value) return
    const { name, endpoint, wsLimit, autoLocation, location } = merged.value
    current.value = latest.value
    Object.assign(f.value, { name, ...connectionFields(endpoint), wsLimit: wsLimit ? String(wsLimit) : '', autoLocation,
      locationOn: !!location, country: location?.country ?? '', region: location?.region ?? '', city: location?.city ?? '', tz: location?.timezone ?? '' })
    if (f.value.clearAuth) {
      f.value.username = ''; f.value.password = ''; f.value.clearAuth = current.value.hasAuthentication
    }
  }
  blocked.value = false; conflict.value = false; checkingTest.value = false; checked.value = false; latest.value = null; error.value = ''
  if (submit) await save()
}
watch([checkPage, checkSearch], () => { checked.value = false; checkedRecords.value = null })
watch([() => props.open, () => props.proxy?.id], ([open]) => {
  controller.abort(); controller = new AbortController(); busy.value = false; detecting.value = false; checking.value = false
  blocked.value = false; checked.value = false; latest.value = null; checkedRecords.value = null; conflict.value = false; checkingTest.value = false
  if (!open) {
    // 凭据输入只活在打开的表单中，取消和终态关闭均释放。
    f.value.password = ''; f.value.username = ''; batchText.value = ''
    return
  }
  mode.value = 'single'; error.value = ''; batchText.value = ''; batchResults.value = []
  prefix.value = t('console.proxy.prefixDefault')
  apply(props.proxy)
}, { immediate: true })
const locked = computed(() => busy.value || detecting.value || checking.value)
const keepAuth = computed(() => !!current.value?.hasAuthentication && !f.value.clearAuth && !f.value.username && !f.value.password)
function connection() {
  const host = f.value.host.trim()
  const bracketed = host.includes(':') && !host.startsWith('[') ? '[' + host + ']' : host
  if (!/^\d+$/.test(f.value.port) || Number(f.value.port) < 1 || Number(f.value.port) > 65535) return null
  const url = parseConnection(f.value.protocol + '://' + bracketed + ':' + f.value.port)
  if (!url) return null
  if (!f.value.clearAuth) { url.username = f.value.username; url.password = f.value.password }
  return url
}
const endpointChanged = computed(() => {
  if (!current.value) return true
  const fields = connectionFields(current.value.endpoint)
  return fields.host !== f.value.host || fields.port !== f.value.port || fields.protocol !== f.value.protocol
})
const cannotProbe = computed(() => keepAuth.value && endpointChanged.value)
function close() { if (!busy.value && !detecting.value) emit('close') }
function batchMessage<T>(item: ProxyBatchResult<T>) {
  if (item.status === 'skipped') return t('console.skipped')
  if (item.status === 'failed') return item.httpStatus === 409 ? t('console.conflict') : item.message
  return t('console.success')
}
async function detect() {
  if (locked.value || blocked.value || cannotProbe.value) return
  const url = connection()
  if (!url) { error.value = t('console.proxy.invalidUrl'); return }
  detecting.value = true; error.value = ''; const signal = controller.signal
  // 只有对已保存代理的测试会写回探测结果。临时地址探测失败时保留表单供直接重试。
  const tested = keepAuth.value ? current.value : null
  try {
    let result
    if (tested) {
      const [item] = await testProxy([{ id: tested.id, revision: tested.revision, detectLocation: true }], requestOptions())
      if (signal.aborted) return
      if (!item || item.status !== 'succeeded') {
        error.value = item ? batchMessage(item) : t('console.unknownResult')
        conflict.value = item?.status === 'failed' && item.httpStatus === 409
        blocked.value = conflict.value || !item || (item.status === 'failed' && (item.httpStatus === 408 || item.httpStatus >= 500))
        checkingTest.value = blocked.value
        return
      }
      current.value = item.data
      emit('saved')
      result = item.data.lastTest
    }
    else result = await probeProxy({ proxyUrl: url.href, detectLocation: true }, requestOptions())
    if (signal.aborted) return
    if (result?.location.status === 'detected') {
      const location = result.location.location
      Object.assign(f.value, { locationOn: true, country: location.country, region: location.region, city: location.city, tz: location.timezone })
    }
    else error.value = result?.location.status === 'failed' ? result.location.message : t('console.proxy.locationFailed')
  }
  catch (cause) {
    if (!signal.aborted && !cancelled(cause)) {
      error.value = operationError(cause)
      conflict.value = !!tested && cause instanceof ApiError && cause.status === 409
      blocked.value = !!tested && (conflict.value || uncertain(cause))
      checkingTest.value = blocked.value
    }
  }
  finally { if (!signal.aborted) detecting.value = false }
}
async function save() {
  if (locked.value || blocked.value) return
  error.value = ''
  const url = connection()
  if (!f.value.name.trim() || Array.from(f.value.name.trim()).length > 100) { error.value = t('console.proxy.nameRequired'); return }
  if (!url) { error.value = t('console.proxy.invalidUrl'); return }
  const limit = f.value.wsLimit === '' ? 0 : Number(f.value.wsLimit)
  if (!/^\d*$/.test(f.value.wsLimit) || !Number.isSafeInteger(limit) || limit < 0 || limit > 4294967295) { error.value = t('console.proxy.invalidLimit'); return }
  if (f.value.locationOn && (!/^[A-Za-z]{2}$/.test(f.value.country) || !f.value.region.trim() || !f.value.city.trim() || !f.value.tz.trim())) { error.value = t('console.proxy.locationRequired'); return }
  const data = { name: f.value.name.trim(), proxyUrl: url.href, maxWebsocketConnections: limit, autoLocation: f.value.autoLocation,
    location: draftLocation.value }
  busy.value = true; checked.value = false; const signal = controller.signal
  checkSearch.value = data.name; checkPage.value = 1
  try {
    if (current.value) {
      // 空白认证字段保留整组原凭据；明确清除或填写新凭据才替换，绝不提交掩码。
      await updateProxy({ ...data, id: current.value.id, revision: current.value.revision, keepAuthentication: keepAuth.value }, requestOptions())
    }
    else {
      const [item] = await createProxy([data], requestOptions())
      if (signal.aborted) return
      if (!item || item.status !== 'succeeded') { error.value = item ? batchMessage(item) : t('console.unknownResult'); blocked.value = !item || (item.status === 'failed' && item.httpStatus >= 500); return }
    }
    if (signal.aborted) return
    f.value.password = ''; f.value.username = ''
    emit('saved')
    emit('close')
    toast.push(t('console.saved'), 'success')
  }
  catch (cause) {
    if (!signal.aborted && !cancelled(cause)) {
      error.value = operationError(cause)
      conflict.value = !!current.value && cause instanceof ApiError && cause.status === 409
      blocked.value = conflict.value || uncertain(cause)
    }
  }
  finally { if (!signal.aborted) busy.value = false }
}
const parsed = computed(() => {
  const seen = new Map<string, number>()
  return batchText.value.split('\n').map((text, i) => ({ text: text.trim(), line: i + 1 })).filter(row => row.text).map(row => {
    const url = parseConnection(row.text, batchProtocol.value)
    const duplicate = url ? seen.get(url.href) : undefined
    if (url && !duplicate) seen.set(url.href, row.line)
    return { ...row, url, error: !url ? t('console.proxy.invalidUrl') : duplicate ? t('console.proxy.batchDuplicate', { number: duplicate }) : '' }
  })
})
const validLines = computed(() => parsed.value.filter(row => !row.error && row.url))
const overLimit = computed(() => parsed.value.length > 100 || new TextEncoder().encode(batchText.value).length > 512 * 1024)
async function addBatch() {
  if (locked.value || blocked.value || !validLines.value.length || overLimit.value) return
  if (!prefix.value.trim() || Array.from(prefix.value.trim()).length > 96) { error.value = t('console.proxy.nameRequired'); return }
  // 固定提交快照；批量响应按序对应，未知结果保留原输入但不自动重放。
  const submitted = [...validLines.value]
  busy.value = true; error.value = ''; batchResults.value = []; checked.value = false
  const signal = controller.signal; checkSearch.value = prefix.value.trim(); checkPage.value = 1
  try {
    const results = await createProxy(submitted.map(row => ({ name: prefix.value.trim() + '-' + String(row.line).padStart(3, '0'), proxyUrl: row.url!.href })), requestOptions())
    if (signal.aborted) return
    const succeeded = new Set<number>()
    const created: OutboundProxyRecord[] = []
    batchResults.value = submitted.map((row, i) => {
      const result = results[i]
      if (result?.status === 'succeeded') { succeeded.add(row.line); created.push(result.data.record) }
      return { line: row.line, status: result?.status === 'failed' && result.httpStatus >= 500 ? 'unknown' : result?.status ?? 'unknown', message: result ? batchMessage(result) : t('console.unknownResult') }
    })
    batchText.value = batchText.value.split('\n').filter((_, i) => !succeeded.has(i + 1)).join('\n')
    blocked.value = batchResults.value.some(row => row.status === 'unknown')
    emit('saved')
    if (testAfter.value && created.length) emit('testCreated', created)
  }
  catch (cause) {
    if (signal.aborted || cancelled(cause)) return
    error.value = operationError(cause); blocked.value = uncertain(cause)
    batchResults.value = submitted.map(row => ({ line: row.line, status: blocked.value ? 'unknown' : 'failed', message: blocked.value ? t('console.unknownResult') : error.value }))
  }
  finally { if (!signal.aborted) busy.value = false }
}

const connChanged = computed(() => endpointChanged.value || !!f.value.username || !!f.value.password || f.value.clearAuth)
const affected = computed(() => current.value?.accountCount ?? 0)
const okLines = validLines
const badLines = computed(() => parsed.value.filter(row => row.error).map(row => ({ ...row, n:row.line })))
const errors = computed(() => ({ name:f.value.name.trim() ? undefined : t('console.proxy.nameRequired'), host:f.value.host.trim() ? undefined : t('console.proxy.invalidUrl'), port:/^\d+$/.test(f.value.port) && +f.value.port > 0 && +f.value.port < 65536 ? undefined : t('console.proxy.invalidUrl'), wsLimit:undefined, location:undefined }))
</script>
<template>
  <UDialog :open="open" :title="proxy ? t('console.proxy.v97dd3d1dbb', { value0: proxy.name }) : t('console.proxy.add')" size="md" @close="close">
    <!-- 冲突面板在正文顶部原地展开；新建结果未知时按名称查找已存在的记录 -->
    <ReconcilePanel v-if="blocked" :notice="current && resolved ? undefined : t(!current ? 'console.proxy.reconcile' : conflict ? 'console.reconcile.conflictNotice' : 'console.reconcile.unknownNotice')" :loading="checking" :error="error" :updated-at="latest?.updatedAt" @retry="checkLatest">
      <template v-if="!current" #check>
        <div class="pf__search"><UInput v-model="checkSearch" :disabled="checking" :placeholder="t('console.proxy.search')" :aria-label="t('console.proxy.search')" @keydown.enter="checkLatest" /><UButton :loading="checking" :disabled="busy || detecting" @click="checkLatest">{{ t('console.search') }}</UButton></div>
        <div v-if="checkedRecords || checked" class="pf__checked">
          <template v-if="checkedRecords"><ul class="pf__sum"><li v-for="record in checkedRecords.items" :key="record.id">{{ record.name }} · {{ record.endpoint }} · v{{ record.revision }}</li></ul><p v-if="!checkedRecords.items.length">{{ t('console.none') }}</p><UPagination v-model:page="checkPage" :page-size="10" :total="checkedRecords.page.total" :disabled="checking" /></template>
          <UButton v-if="checked" @click="reconcile(true)">{{ t('console.proxy.checkedCreate') }}</UButton>
        </div>
      </template>
      <template v-if="latest && current">
        <ConfigComparison :keep-hint="submitOnKeep" :baseline="fields(current)" :before="draftView" :after="fields(latest)" :labels="compareLabels" :pending-secret="changeAuth" :format="(path, value) => path[0] === 'wsLimit' && value === 0 ? t('console.unlimited') : undefined" caption="" />
        <p v-if="changeAuth" class="faint">{{ t(f.clearAuth ? 'console.proxy.removeCredentials' : 'console.proxy.replaceCredentials') }}</p>
        <UNotice v-if="confirmAddress && merged" tone="warn">{{ t('console.proxy.verifyAddress', { endpoint: merged.endpoint }) }}</UNotice>
      </template>
    </ReconcilePanel>
    <div v-show="!conflictView" class="pf__body" :inert="locked || blocked">
      <div v-if="!proxy" class="pf__mode"><USegmented v-model="mode" :aria-label="t('console.account.method')" :options="[{ label: t('console.proxy.single'), value: 'single' }, { label: t('console.proxy.batch'), value: 'batch' }]" /></div>

      <template v-if="mode === 'single'">
        <UFormSection :title="t('console.proxy.v82479cb6ca')">
          <UFormGrid>
            <UField :label="t('console.proxy.v301c2350f4')" required :error="errors.name"><UInput v-model="f.name" :placeholder="t('console.proxy.v94f7dd75d9')" :aria-label="t('console.proxy.v301c2350f4')" /></UField>
            <UField :label="t('console.requests.fields.protocol')"><USelect v-model="f.protocol" :options="protocols" :aria-label="t('console.requests.fields.protocol')" /></UField>
            <UField :label="t('console.proxy.host')" required :error="errors.host"><UInput v-model="f.host" placeholder="proxy.example.com" :aria-label="t('console.proxy.host')" mono /></UField>
            <UField :label="t('console.proxy.port')" required :error="errors.port"><UInput v-model="f.port" :placeholder="t('console.proxy.vfd3fe75330')" :aria-label="t('console.proxy.port')" mono /></UField>
          </UFormGrid>
        </UFormSection>

        <UFormSection :title="t('console.proxy.authentication')">
          <UFormGrid>
            <UField :label="t('common.v1a3f0617d6')"><UInput v-model="f.username" name="proxy-auth-user" :disabled="f.clearAuth" :placeholder="t('common.v537352400c')" :aria-label="t('common.v1a3f0617d6')" /></UField>
            <UField :label="t('console.auth.password')" :hint="current?.hasAuthentication ? t('console.proxy.v7cb0610a3a') : t('console.proxy.v6f34a04730')"><UInput v-model="f.password" name="proxy-auth-secret" type="password" autocomplete="new-password" :disabled="f.clearAuth" :placeholder="current?.hasAuthentication ? t('console.proxy.v093323eb07') : t('common.v537352400c')" :aria-label="t('console.auth.password')" mono /></UField>
            <UField :label="t('console.proxy.v7d53662e00')" :error="errors.wsLimit" :hint="t('console.proxy.v2a548e1be6')"><UInput v-model="f.wsLimit" unlimited-hint :aria-label="t('console.proxy.vb018cb1d2a')" mono /></UField>
            <!-- 清除认证只在已保存过凭据时有意义；其余情况占位保持两列对齐，不改变高度 -->
            <UField :label="t('console.proxy.clearAuth')" :hint="t('console.proxy.vc51e4cde63')"><USwitch v-model="f.clearAuth" :label="t('console.proxy.clearAuth')" :disabled="!current?.hasAuthentication" /></UField>
          </UFormGrid>
        </UFormSection>
        <UNotice v-if="connChanged && affected" tone="warn" class="pf__n">{{ t('console.proxy.v8d97d9f054') }} {{ affected }} {{ t('console.proxy.v20ef002d75') }}</UNotice>

        <!-- 位置字段在开关关闭时置灰保留，不隐藏：切换开关不改变弹窗高度 -->
        <UFormSection :title="t('console.proxy.vaac9340dcf')" :note="t('console.proxy.veae9e595c8')">
          <UFormGrid>
            <UField :label="t('console.settings.locationEnabled')" :error="errors.location"><USwitch v-model="f.locationOn" :label="t('console.settings.locationEnabled')" /></UField>
            <UField :label="t('console.settings.detectLocation')"><UButton size="sm" :loading="detecting" @click="detect"><template #icon><LocateFixed :size="14" /></template>{{ t('console.proxy.v124b498421') }}</UButton></UField>
            <UField :label="t('console.settings.location.country')" :hint="t('common.vab4261cb8d')"><UInput v-model="f.country" :disabled="!f.locationOn" placeholder="SG" :aria-label="t('console.settings.location.country')" mono /></UField>
            <UField :label="t('console.settings.location.timezone')"><UInput v-model="f.tz" :disabled="!f.locationOn" placeholder="Asia/Singapore" :aria-label="t('common.vb5d72c5c00')" mono /></UField>
            <UField :label="t('console.settings.location.region')"><UInput v-model="f.region" :disabled="!f.locationOn" :aria-label="t('console.settings.location.region')" /></UField>
            <UField :label="t('console.settings.location.city')"><UInput v-model="f.city" :disabled="!f.locationOn" :aria-label="t('console.settings.location.city')" /></UField>
          </UFormGrid>
        </UFormSection>
      </template>

      <template v-else>
        <!-- 代理列表是录入类字段，需要整行宽度 -->
        <UFormSection :title="t('console.proxy.v5c085b6168')" :note="t('console.proxy.v3f0d016f41')">
          <UField :label="t('console.proxy.vedd2d3fffe')" :hint="t('console.proxy.v7d64747794')">
            <textarea v-model="batchText" rows="6" class="mono pf__area" placeholder="proxy-a.internal:7890&#10;socks5://user:pass@proxy-b.internal:1080" :aria-label="t('console.proxy.v5c085b6168')" />
          </UField>
        </UFormSection>
        <UFormSection :title="t('console.proxy.vd063937855')">
          <UFormGrid>
            <UField :label="t('console.proxy.ve347e7dc74')" :hint="t('console.proxy.v352c396268')"><USelect v-model="batchProtocol" :options="protocols" :aria-label="t('console.proxy.ve347e7dc74')" /></UField>
            <UField :label="t('console.proxy.prefix')" :hint="t('console.proxy.va272fa2c7e')"><UInput v-model="prefix" :aria-label="t('console.proxy.prefix')" /></UField>
            <UField :label="t('console.proxy.vdb882c5c6d')" :hint="t('console.proxy.v5ca259c757')"><USwitch v-model="testAfter" :label="t('console.proxy.vdb882c5c6d')" /></UField>
          </UFormGrid>
        </UFormSection>
        <div v-if="parsed.length" class="pf__sum">
          <b class="num">{{ t('common.v76e547a8fa') }} {{ parsed.length }} {{ t('console.proxy.va14d0be302') }}{{ okLines.length }} {{ t('console.proxy.vc0f60e2202') }}{{ badLines.length }} {{ t('console.proxy.v75c1b152cf') }}</b>
          <ul v-if="badLines.length"><li v-for="l in badLines.slice(0, 5)" :key="l.n">{{ t('console.proxy.vaf50a0fe2a') }} {{ l.n }} {{ t('console.proxy.va9e8c256cb') }}{{ l.error }}</li></ul>
          <p v-if="overLimit" class="pf__err">{{ t('console.proxy.v7504c21dea') }}</p>
        </div>
        <template v-if="batchResults.length">
          <UNotice class="pf__n">{{ t('console.proxy.batchPartial') }}</UNotice>
          <ul class="pf__sum"><li v-for="row in batchResults" :key="row.line">{{ t('console.proxy.line', { number: row.line }) }} · {{ t(row.status === 'succeeded' ? 'console.success' : row.status === 'unknown' ? 'console.unknown' : 'console.' + row.status) }} · {{ row.message }}</li></ul>
        </template>
      </template>
    </div>

    <UNotice v-if="error && !blocked" tone="danger" class="pf__n">{{ error }}</UNotice>
    <template #footer>
      <!-- 冲突视图只给取舍按钮，关闭仍可用右上角 -->
      <UButton v-if="!(blocked && current)" @click="close">{{ t('console.cancel') }}</UButton>
      <UButton v-if="blocked && current && resolved" variant="primary" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton>
      <template v-else-if="blocked && current">
        <UButton :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton>
        <UButton variant="primary" :disabled="!canKeep" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton>
      </template>
      <UButton v-else-if="mode === 'single'" variant="primary" :loading="busy" :disabled="locked || blocked" @click="save">{{ t('console.proxy.v696f75ead1') }}</UButton>
      <UButton v-else variant="primary" :loading="busy" :disabled="locked || blocked || !okLines.length || overLimit" @click="addBatch">{{ t('console.add') }} {{ okLines.length }} {{ t('common.vf004f1d84c') }}</UButton>
    </template>
  </UDialog>
</template>
<style scoped>
/* 正文固定最大高度、内部滚动：展开内容时弹窗不会被撑出屏幕 */
/* 批量模式冲突时面板与表单区同时显示，表单区的负外边距不能压住面板 */
.rp ~ .pf__body { margin-top: 0; }
/* 正文网格之外的错误提示需要自带间距 */
.pf__body ~ .pf__n { margin-top: var(--space-3); }
.pf__checked { display: grid; gap: var(--space-2); }
.pf__search { display: flex; gap: var(--space-2); }
.pf__search > :first-child { flex: 1; }
.pf__body { display: grid; gap: var(--space-5); align-content: start; max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
.pf__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-xs); resize: vertical; }
.pf__sum { display: grid; gap: 4px; font-size: var(--text-sm); }
.pf__sum ul { margin: 0; padding-left: 1.1em; color: var(--danger); }
.pf__err { color: var(--danger); font-size: var(--text-sm); margin-top: var(--space-2); }
</style>
