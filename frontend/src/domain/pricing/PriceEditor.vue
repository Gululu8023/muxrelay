<script setup lang="ts">
import { computed, onScopeDispose, ref, watch } from 'vue'
import { onBeforeRouteLeave } from 'vue-router'
import { useConfirm } from '@/composables/useConfirm'
import ConfigComparison from '@/patterns/ConfigComparison.vue'
import { UButton, UDialog, UField, UFormGrid, UFormSection, UInput, UNotice, USegmented } from '@/ui'
import { getPricing, getPricingModel, updatePricing } from '@/api/modules/pricing'
import type { ModelPricing, PriceBand, PriceRow, PricingDetail, TokenPrices } from '@/api/modules/pricing'
import { ApiError } from '@/api/request'
import { operationError } from '@/utils/errors'
import { useToast } from '@/composables/useToast'
import { formatUsd, t } from '@/i18n'
import { multiplierBps, priceBands, priceFields, scaledDecimal } from './amounts'
const props = defineProps<{ open: boolean, row: PriceRow | null, providers: string[], revision: number, initialProvider?: string }>()
const emit = defineEmits<{ close: [], saved: [] }>()
const { confirm } = useConfirm()
const provider = ref('openai'), model = ref(''), multiplier = ref('1'), revision = ref(0)
const bands = ref<Record<PriceBand, { enabled: boolean, prices: TokenPrices }>>({} as Record<PriceBand, { enabled: boolean, prices: TokenPrices }>)
const detail = ref<PricingDetail | null>(null), latest = ref<{ detail: PricingDetail | null, revision: number } | null>(null)
const loading = ref(false), busy = ref(false), blocked = ref(false), error = ref(''), baseline = ref('')
let controller: AbortController | undefined
const toast = useToast(), signature = () => JSON.stringify({ provider: provider.value, model: model.value, multiplier: multiplier.value, bands: bands.value })
const visibleBands = computed(() => provider.value === 'anthropic' ? priceBands.filter(band => ['standard', 'fast', 'long_standard', 'long_fast'].includes(band)) : priceBands)
const comparisonDraft = computed(() => ({ multiplierBps: multiplierBps(multiplier.value) ?? multiplier.value, bands: Object.fromEntries(visibleBands.value.map(band => [band, bands.value[band]?.enabled ? bands.value[band].prices : detail.value?.sourcePricing?.bands[band]])) }))
const changed = computed(() => baseline.value !== '' && signature() !== baseline.value)
function apply(value: PricingDetail | null, configRevision: number) {
  detail.value = value; revision.value = configRevision; multiplier.value = String((value?.pricing.multiplierBps ?? 10000) / 10000)
  bands.value = Object.fromEntries(priceBands.map(band => [band, { enabled: value ? !!value.override?.bands[band] : band === 'standard', prices: { ...(value?.override?.bands[band] ?? value?.pricing.bands[band] ?? { input: '', output: '', cacheRead: '', cacheWrite: '' }) } }])) as typeof bands.value
  baseline.value = signature(); blocked.value = false; latest.value = null
}
async function load(check = false) {
  if (loading.value || busy.value) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; loading.value = true; error.value = ''
  try {
    let value: PricingDetail | null, configRevision: number
    try { value = await getPricingModel({ provider: provider.value, model: model.value }, { signal, silent: true }); configRevision = value.configRevision }
    catch (cause) {
      if (!check || !(cause instanceof ApiError) || cause.status !== 404) throw cause
      value = null; configRevision = (await getPricing({ page: 1, pageSize: 1 }, { signal, silent: true })).configRevision
    }
    if (!signal.aborted) { if (check) latest.value = { detail: value, revision: configRevision }; else apply(value, configRevision) }
  } catch (cause) { if (!signal.aborted) error.value = operationError(cause) }
  finally { if (!signal.aborted) loading.value = false }
}
watch(() => props.open, open => {
  controller?.abort(); busy.value = false; loading.value = false; blocked.value = false; error.value = ''; latest.value = null; baseline.value = ''; detail.value = null
  if (!open) return
  provider.value = props.row?.provider ?? props.initialProvider ?? props.providers[0] ?? 'openai'; model.value = props.row?.model ?? ''
  if (props.row) void load(); else apply(null, props.revision)
})
function reconcile(keep: boolean) {
  if (!latest.value) return
  if (keep) { detail.value = latest.value.detail; revision.value = latest.value.revision; latest.value = null; blocked.value = false }
  else apply(latest.value.detail, latest.value.revision)
  error.value = ''
}
const valid = computed(() => {
  if (!model.value || new TextEncoder().encode(model.value).length > 128 || /[\s\u0000-\u001f\u007f]/.test(model.value) || multiplierBps(multiplier.value) === null) return false
  if (!detail.value?.sourcePricing && !bands.value.standard?.enabled) return false
  return visibleBands.value.every(band => !bands.value[band]?.enabled || priceFields.every(field => scaledDecimal(bands.value[band].prices[field], 10000000000n) !== null))
})
async function canClose() { return !busy.value && (!changed.value || await confirm(t('console.pricing.unsaved'))) }
async function close() { if (await canClose()) emit('close') }
onBeforeRouteLeave(() => !props.open || canClose())
onScopeDispose(() => controller?.abort())
async function save() {
  if (!valid.value || busy.value || loading.value || blocked.value) return
  controller?.abort(); controller = new AbortController(); const signal = controller.signal; busy.value = true; error.value = ''
  const pricing: ModelPricing = { multiplierBps: multiplierBps(multiplier.value)!, bands: Object.fromEntries(visibleBands.value.filter(band => bands.value[band].enabled).map(band => [band, { ...bands.value[band].prices }])) }
  try {
    if (!props.row && !detail.value) {
      try {
        const existing = await getPricingModel({ provider: provider.value, model: model.value }, { signal, silent: true })
        if (!signal.aborted) { latest.value = { detail: existing, revision: existing.configRevision }; blocked.value = true; error.value = t('console.pricing.alreadyExists') }
        return
      } catch (cause) {
        if (!(cause instanceof ApiError && cause.status === 404)) throw cause
      }
      // 新建只接受确认不存在的名称；配置版本 CAS 防止检查后其他操作者新增同名模型。
    }
    await updatePricing({ configRevision: revision.value, provider: provider.value, models: [model.value], change: { action: 'replace', pricing } }, { signal, silent: true })
    if (!signal.aborted) { toast.push(t('console.saved'), 'success'); emit('saved'); emit('close') }
  } catch (cause) { if (!signal.aborted) { error.value = operationError(cause); blocked.value = !(cause instanceof ApiError && cause.status >= 400 && cause.status < 500 && ![408, 409].includes(cause.status)) } }
  finally { if (!signal.aborted) busy.value = false }
}
</script>
<template>
  <UDialog :open="open" :title="t(row ? 'console.pricing.edit' : 'console.pricing.add')" :description="t('console.pricing.description')" size="md" @close="close">
    <UNotice v-if="error" tone="danger">{{ error }}</UNotice>
    <UButton v-if="!baseline" :loading="loading" @click="load()">{{ t('console.retry') }}</UButton>
    <div v-if="blocked"><UNotice tone="warn">{{ t('console.pricing.reconcile') }}</UNotice><UButton :loading="loading" @click="load(true)">{{ t('console.group.checkLatest') }}</UButton><template v-if="latest"><ConfigComparison v-if="latest.detail" kind="pricing" :before="comparisonDraft" :after="latest.detail.pricing" /><p v-else>{{ t('console.pricing.notFound') }}</p><UButton @click="reconcile(false)">{{ t('console.group.useLatest') }}</UButton><UButton @click="reconcile(true)">{{ t('console.group.keepDraft') }}</UButton></template></div>
    <fieldset v-if="baseline" class="pr__body" :disabled="busy || loading">
      <UFormSection :title="t('console.requests.dimensions.model')"><UFormGrid>
        <UField :label="t('console.pricing.model')" :hint="t('console.pricing.modelHint')" required><UInput v-model="model" :disabled="!!row || blocked" :aria-label="t('console.pricing.model')" mono /></UField>
        <UField :label="t('console.pricing.multiplier')" :hint="t('console.pricing.multiplierHint')"><UInput v-model="multiplier" :aria-label="t('console.pricing.multiplier')" unit="×" mono /></UField>
      </UFormGrid></UFormSection>
      <UFormSection v-for="band in visibleBands" :key="band" :title="band === 'standard' ? t('console.pricing.vaf05b87cf6') : t('console.pricing.bands.' + band)" :note="t('console.pricing.v37c1118323')"><UFormGrid>
        <UField :label="t('console.pricing.vfef5e557f5')" span :hint="t('console.pricing.bandHint')"><USegmented :model-value="bands[band].enabled ? 'custom' : 'source'" :options="[{ label: t('console.pricing.vc24d13180f'), value: 'source' }, { label: t('console.guard.ruleSource.custom'), value: 'custom' }]" :aria-label="t('console.pricing.vfef5e557f5')" @update:model-value="value => bands[band].enabled = value === 'custom'" /></UField>
        <UField v-for="field in priceFields" :key="field" :label="t('console.pricing.prices.' + field)" :hint="t('console.pricing.sourcePrice', { value: formatUsd(detail?.sourcePricing?.bands[band]?.[field] ?? null, 'exact') })"><UInput v-model="bands[band].prices[field]" :disabled="!bands[band].enabled" :aria-label="t('console.pricing.bands.' + band) + ' ' + t('console.pricing.prices.' + field)" mono /></UField>
      </UFormGrid></UFormSection>
    </fieldset>
    <UNotice v-if="baseline && !valid" tone="warn">{{ t('console.pricing.validation') }}</UNotice>
    <template #footer><UButton :disabled="busy" @click="close">{{ t('console.cancel') }}</UButton><UButton variant="primary" :loading="busy" :disabled="!valid || loading || blocked || !changed" @click="save">{{ t('console.save') }}</UButton></template>
  </UDialog>
</template>
<style scoped>
/* 弹窗正文固定最大高度、内部滚动 */
.pr__body { max-height: min(560px, 65vh); overflow: auto; margin: calc(var(--space-1) * -1); padding: var(--space-1); }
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
