<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import ReconcilePanel from '@/patterns/ReconcilePanel.vue'
import { mergeConfig, sameConfig } from '@/patterns/mergeConfig'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import { getPricing, getPricingModel, updatePricing } from '@/api/modules/pricing'
import type { ModelPricing, PriceBand, PriceRow, PricingDetail, TokenPrices } from '@/api/modules/pricing'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { useToast } from '@/composables/useToast'
import { formatUsd, t } from '@/i18n'
import { formatMultiplier, multiplierBps, priceBands, priceFields, scaledDecimal } from './amounts'
const props = defineProps<{ open: boolean, row: PriceRow | null, providers: string[], revision: number, initialProvider?: string }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const { confirm } = useConfirm()
const provider = ref('openai'), model = ref(''), multiplier = ref('1'), revision = ref(0)
const bands = ref<Record<PriceBand, { enabled: boolean, prices: TokenPrices }>>({} as Record<PriceBand, { enabled: boolean, prices: TokenPrices }>)
const detail = ref<PricingDetail | null>(null), latest = ref<{ detail: PricingDetail | null, revision: number } | null>(null)
const loading = ref(false), busy = ref(false), error = ref(''), ready = ref(false)
const issue = ref<'conflict' | 'unknown' | 'exists' | null>(null), blocked = computed(() => issue.value !== null)
const notice = computed(() => t(issue.value === 'exists' ? 'console.pricing.alreadyExists' : issue.value === 'unknown' ? 'console.reconcile.unknownNotice' : 'console.reconcile.conflictNotice'))
// 对比表回传：已没有待取舍的差异（修改已生效或与最新值相同）时，底栏只给一个完成按钮
const resolved = ref(false)
let controller: AbortController | undefined
const toast = useToast()
const visibleBands = computed(() => provider.value === 'anthropic' ? priceBands.filter(band => ['standard', 'fast', 'long_standard', 'long_fast'].includes(band)) : priceBands)
const emptyPrices = { input: '', output: '', cacheRead: '', cacheWrite: '' }
// replace 只提交人工覆盖。即使单价相同，覆盖与继承也会在下次同步时产生不同结果。
function editable(value: PricingDetail | null): ModelPricing {
  return { multiplierBps: value?.pricing.multiplierBps ?? 10000, bands: value ? value.override?.bands ?? {} : { standard: emptyPrices } }
}
const baseline = computed(() => editable(detail.value))
const draft = computed<ModelPricing | null>(() => {
  const bps = multiplierBps(multiplier.value)
  if (bps === null) return null
  const overrides: ModelPricing['bands'] = {}
  for (const band of visibleBands.value) {
    if (!bands.value[band]?.enabled) continue
    const prices = { ...bands.value[band].prices }
    for (const field of priceFields) {
      if (scaledDecimal(prices[field], 10000000000n) === null && prices[field] !== '') return null
      // 与服务端返回的十进制文本对齐，避免将 1.0000 和 1 判成两次改价。
      prices[field] = prices[field].replace(/^0+(?=\d)/, '').replace(/(\.\d*?)0+$/, '$1').replace(/\.$/, '')
    }
    overrides[band] = prices
  }
  return { multiplierBps: bps, bands: overrides }
})
function comparison(pricing: ModelPricing, value: PricingDetail | null) {
  return { multiplierBps: pricing.multiplierBps, bands: { manual: pricing.bands, source: value?.sourcePricing?.bands ?? {} } }
}
const changed = computed(() => ready.value && (model.value !== (detail.value?.model ?? '') || !sameConfig(draft.value, baseline.value)))
function apply(value: PricingDetail | null, configRevision: number, pricing = editable(value)) {
  detail.value = value; revision.value = configRevision; multiplier.value = formatMultiplier(pricing.multiplierBps)
  bands.value = Object.fromEntries(priceBands.map(band => [band, { enabled: !!pricing.bands[band], prices: { ...(pricing.bands[band] ?? value?.sourcePricing?.bands[band] ?? emptyPrices) } }])) as typeof bands.value
  ready.value = true; issue.value = null; latest.value = null; error.value = ''
}
// 冲突或结果未知时自动读取最新版本；冲突说明只由冲突视图顶部给出，不再另显错误提示。
watch(blocked, value => { if (value && !latest.value) void load(true) })
async function load(check = false) {
  if (loading.value || busy.value) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; loading.value = true; error.value = ''
  if (check) latest.value = null
  try {
    let value: PricingDetail | null, configRevision: number
    try { value = await getPricingModel({ provider: provider.value, model: model.value }, { signal, silent: true }); configRevision = value.configRevision }
    catch (cause) {
      if (signal.aborted || !check || !(cause instanceof ApiError) || cause.status !== 404) throw cause
      value = null; configRevision = (await getPricing({ page: 1, pageSize: 1 }, { signal, silent: true })).configRevision
    }
    if (!signal.aborted) { if (check) latest.value = { detail: value, revision: configRevision }; else apply(value, configRevision) }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
watch([() => props.open, () => props.row?.provider ?? props.initialProvider, () => props.row?.model], ([open]) => {
  controller?.abort(); busy.value = false; loading.value = false; issue.value = null; error.value = ''; latest.value = null; ready.value = false; detail.value = null
  if (!open) return
  provider.value = props.row?.provider ?? props.initialProvider ?? props.providers[0] ?? 'openai'; model.value = props.row?.model ?? ''
  if (props.row) void load(); else apply(null, props.revision)
})
// 仅对仍在目录内的已有模型直接改价；新建查重与模型移除都保留手动保存。
const submitOnKeep = computed(() => !!props.row && !!detail.value && !!latest.value?.detail)
async function reconcile(keep: boolean) {
  if (!latest.value || loading.value || !draft.value) return
  const { detail: current, revision: version } = latest.value
  const saved = editable(current)
  // 模型已移除时没有可合并的最新档位，保留原草稿并在手动保存前重新查重。
  const next = current ? mergeConfig(baseline.value, draft.value, saved) : draft.value
  // 使用最新版本即放弃草稿，本身就是确认：直接关闭（不再询问未保存修改）并让列表刷新到最新版本，不再回到表单。
  if (!keep || (current && sameConfig(next, saved))) { emit('saved'); emit('close'); return }
  const submit = submitOnKeep.value
  apply(current, version, next)
  if (submit) await save()
}
const valid = computed(() => {
  if (!draft.value || !model.value || new TextEncoder().encode(model.value).length > 128 || /[\s\u0000-\u001f\u007f]/.test(model.value)) return false
  if (!detail.value?.sourcePricing && !draft.value.bands.standard) return false
  return Object.values(draft.value.bands).every(prices => priceFields.every(field => prices[field] !== ''))
})
async function canClose() { return !busy.value && (!changed.value || await confirm(t('console.pricing.unsaved'))) }
async function close() { if (await canClose()) emit('close') }
onBeforeRouteLeave(() => !props.open || canClose())
onScopeDispose(() => controller?.abort())
async function save() {
  if (!changed.value || !draft.value || !valid.value || busy.value || loading.value || blocked.value) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; busy.value = true; error.value = ''
  const pricing = draft.value, identity = { provider: provider.value, model: model.value }
  try {
    if (!detail.value) {
      try {
        const existing = await getPricingModel(identity, { signal, silent: true })
        if (!signal.aborted) { latest.value = { detail: existing, revision: existing.configRevision }; issue.value = 'exists' }
        return
      } catch (cause) {
        if (signal.aborted) return
        if (!(cause instanceof ApiError && cause.status === 404)) { error.value = operationError(cause); return }
      }
      // 新建只接受确认不存在的名称；配置版本 CAS 防止检查后其他操作者新增同名模型。
    }
    await updatePricing({ configRevision: revision.value, provider: identity.provider, models: [identity.model], change: { action: 'replace', pricing } }, { signal, silent: true })
    if (!signal.aborted) { toast.push(t('console.saved'), 'success'); emit('saved'); emit('close') }
  } catch (cause) {
    if (signal.aborted) return
    if (cause instanceof ApiError && cause.status === 409) issue.value = 'conflict'
    else if (cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && cause.status !== 408) error.value = operationError(cause)
    else issue.value = 'unknown'
  }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <UDialog :open="open" :title="t(row || detail ? 'console.pricing.edit' : 'console.pricing.add')" :description="blocked ? undefined : t('console.pricing.description')" size="md" @close="close">
    <UNotice v-if="error && !blocked" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!ready" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <ReconcilePanel v-if="blocked" :notice="resolved ? undefined : notice" :loading="loading" :error="error" @retry="load(true)">
      <p v-if="latest" class="faint"><span class="mono">{{ provider }} / {{ model }}</span> · {{ t('console.reconcile.revision', { revision: latest.revision }) }}</p>
      <ConfigComparison v-if="latest?.detail && draft" v-model:resolved="resolved" :keep-hint="submitOnKeep" kind="pricing" mono :baseline="comparison(baseline, detail)" :before="comparison(draft, detail)" :after="comparison(editable(latest.detail), latest.detail)" caption="" /><p v-else-if="latest" class="faint">{{ t('console.pricing.notFound') }}</p>
    </ReconcilePanel>
    <fieldset v-if="ready" v-show="!blocked" class="pr__body" :disabled="busy || loading || blocked">
      <UFormSection :title="t('console.requests.dimensions.model')"><UFormGrid>
        <UField :label="t('console.pricing.model')" :hint="t('console.pricing.modelHint')" required><UInput v-model="model" :disabled="!!row || !!detail || blocked" :aria-label="t('console.pricing.model')" mono /></UField>
        <UField :label="t('console.pricing.multiplier')" :hint="t('console.pricing.multiplierHint')"><UInput v-model="multiplier" :aria-label="t('console.pricing.multiplier')" unit="×" mono /></UField>
      </UFormGrid></UFormSection>
      <UFormSection v-for="band in visibleBands" :key="band" :title="band === 'standard' ? t('console.pricing.vaf05b87cf6') : t('console.pricing.bands.' + band)" :note="t('console.pricing.v37c1118323')"><UFormGrid>
        <UField :label="t('console.pricing.vfef5e557f5')" span :hint="t('console.pricing.bandHint')"><USegmented :model-value="bands[band].enabled ? 'custom' : 'source'" :options="[{ label: t('console.pricing.vc24d13180f'), value: 'source' }, { label: t('console.guard.ruleSource.custom'), value: 'custom' }]" :aria-label="t('console.pricing.vfef5e557f5')" @update:model-value="value => bands[band].enabled = value === 'custom'" /></UField>
        <UField v-for="field in priceFields" :key="field" :label="t('console.pricing.prices.' + field)" :hint="t('console.pricing.sourcePrice', { value: formatUsd(detail?.sourcePricing?.bands[band]?.[field] ?? null, 'exact') })"><UInput v-model="bands[band].prices[field]" :disabled="!bands[band].enabled" :aria-label="t('console.pricing.bands.' + band) + ' ' + t('console.pricing.prices.' + field)" mono /></UField>
      </UFormGrid></UFormSection>
    </fieldset>
    <UNotice v-if="ready && !valid && !blocked" tone="warn">{{ t('console.pricing.validation') }}</UNotice>
    <template #footer><UButton v-if="!blocked" :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton><UButton v-if="blocked && resolved" variant="primary" :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.done') }}</UButton><template v-else-if="blocked"><UButton :disabled="!latest" @click="reconcile(false)">{{ t('console.reconcile.useLatest') }}</UButton><UButton variant="primary" :disabled="!latest" @click="reconcile(true)">{{ t('console.reconcile.keepMine') }}</UButton></template><UButton v-else variant="primary" :loading="busy" :disabled="!valid || loading || blocked || !changed" @click="save">{{ t('console.save') }}</UButton></template>
  </UDialog>
</template>
<style scoped>
/* 弹窗正文固定最大高度、内部滚动 */
.pr__body { display: grid; gap: var(--space-5); align-content: start; max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
.pr__ph { display: inline-block; width: 28px; height: 28px; }
.pr__sync { font-size: var(--text-xs); }
.pr__m { display: flex; align-items: center; gap: 8px; }
.pr__old { margin-right: 6px; color: var(--text-3); text-decoration: line-through; font-size: var(--text-xs); }
.pr__n { margin-top: var(--space-3); }
.pr__diff { margin: 0; padding: 0; list-style: none; }
.pr__diff li { display: grid; grid-template-columns: auto 1fr auto auto auto; align-items: center; gap: var(--space-3); padding: 9px 0; border-bottom: 1px solid var(--line); font-size: var(--text-sm); }
.pr__diff li.is-keep { opacity: 0.7; }
fieldset { border: 0; margin: 0; padding: 0; min-width: 0; } pre { max-height: 200px; overflow: auto; font-size: var(--text-xs); }
</style>
