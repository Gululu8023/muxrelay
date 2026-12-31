<script setup lang="ts">
import { computed, ref } from 'vue'
import { Copy, Download, RefreshCw, Search } from '@lucide/vue'
import { UBadge, UButton, UDialog, UIconButton, UInput, UNotice, USwitch } from '@/ui'
import { quality, type Library } from '@/api/modules/quality'
import { useConfirm } from '@/composables/useConfirm'
import { useToast } from '@/composables/useToast'
import { formatDate, t } from '@/i18n'
import { failureText } from './present'

const emit = defineEmits<{ close: [], changed: [] }>()
const { confirm } = useConfirm(), { push } = useToast()
const bank = ref<Library>(), busy = ref(''), error = ref(''), search = ref('')
const fresh = computed(() => !!bank.value?.latest && Date.parse(bank.value.latest) > Date.parse(bank.value.current))
// 回退后保留的是较新的版本，不能再称为上一版本。
const canRollback = computed(() => !!bank.value?.previous && (!bank.value.previousVersion || Date.parse(bank.value.previousVersion) < Date.parse(bank.value.current)))
const shown = computed(() => bank.value?.models.filter(m => m.toLowerCase().includes(search.value.trim().toLowerCase())) ?? [])
async function load() {
  error.value = ''
  try { bank.value = await quality.library() }
  catch (e) { error.value = failureText(e) }
}
void load()
async function change(action: string, done?: () => string) {
  if (busy.value) return
  const previous = bank.value?.digest
  busy.value = action
  try {
    bank.value = await quality.update(action)
    const message = done?.()
    if (message) push(message, 'success')
  } catch (e) {
    push(failureText(e), 'danger')
    await load()
  } finally {
    busy.value = ''
    if (bank.value && bank.value.digest !== previous) emit('changed')
  }
}
async function rollback() {
  if (!canRollback.value) return
  const previous = bank.value?.previousVersion
  const message = previous ? t('quality.rollbackMessage', { time: formatDate(previous) }) : t('quality.rollbackCached', { digest: bank.value!.previous!.slice(0, 12) })
  if (await confirm({ title: t('quality.rollbackTitle'), message, confirmText: t('quality.rollbackConfirm') }))
    await change('rollback', () => t('quality.rolledBack'))
}
function copy() { void navigator.clipboard.writeText(bank.value!.digest).then(() => push(t('quality.digestCopied'), 'success'), () => push(t('quality.copyFailed'), 'danger')) }
</script>

<template>
  <UDialog open size="md" :title="t('quality.bank')" :description="t('quality.network')" @close="!busy && emit('close')">
    <div v-if="bank" class="qb">
      <div class="qb__version">
        <div>
          <p><b>{{ t('quality.versionOf', { time: formatDate(bank.current) }) }}</b><UBadge v-if="!fresh && bank.checked && !bank.failed" tone="ok">{{ t('quality.upToDate') }}</UBadge><UIconButton size="sm" :label="t('quality.copyDigest')" @click="copy"><Copy :size="13" /></UIconButton></p>
          <small>
            <span v-if="bank.failed" class="t-warn" :title="bank.result">{{ t('quality.checkFailed', { time: bank.checked ? formatDate(bank.checked) : '' }) }}</span>
            <template v-else-if="fresh">{{ t('quality.upgradable', { time: formatDate(bank.latest) }) }}</template>
            <template v-else>{{ bank.checked ? t('quality.checked', { time: formatDate(bank.checked) }) : t('quality.neverChecked') }}</template>
            <button v-if="canRollback" type="button" :disabled="!!busy" @click="rollback">{{ t('quality.rollback') }}</button>
          </small>
        </div>
        <span :title="t('quality.automaticHint')">{{ t('quality.automatic') }}<USwitch :model-value="bank.auto" :label="t('quality.automatic')" :disabled="!!busy" @update:model-value="change($event ? 'enable' : 'disable')" /></span>
        <UButton v-if="fresh" variant="primary" :loading="busy === 'update'" :disabled="!!busy" @click="change('update', () => t('quality.updated'))"><template #icon><Download :size="14" /></template>{{ t('quality.update') }}</UButton>
        <UButton v-else :loading="busy === 'check'" :disabled="!!busy" @click="change('check', () => fresh ? '' : t('quality.upToDate'))"><template #icon><RefreshCw :size="14" /></template>{{ t('quality.check') }}</UButton>
      </div>
      <section>
        <header><h3>{{ t('quality.included') }}<span>{{ bank.models.length }}</span></h3><UInput v-model="search" :placeholder="t('quality.searchModel')" clearable><template #icon><Search :size="14" /></template></UInput></header>
        <div class="qb__models"><span v-for="m in shown" :key="m">{{ m }}</span><p v-if="!shown.length">{{ t('quality.noModel') }}</p></div>
      </section>
    </div>
    <UNotice v-else-if="error" tone="danger">{{ error }}<template #actions><UButton size="sm" @click="load">{{ t('console.retry') }}</UButton></template></UNotice>
    <p v-else class="qb__wait">{{ t('quality.loading') }}</p>
    <template #footer><UButton :disabled="!!busy" @click="emit('close')">{{ t('console.close') }}</UButton></template>
  </UDialog>
</template>

<style scoped>
.qb { display: grid; gap: var(--space-4); }
.qb__version { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; padding-bottom: var(--space-4); border-bottom: 1px solid var(--line); } .qb__version > div { flex: 1; display: grid; gap: 2px; min-width: max-content; }
.qb__version p { display: flex; align-items: center; gap: 6px; margin: 0; } .qb__version b { font-size: var(--text-md); font-weight: 650; font-variant-numeric: tabular-nums; white-space: nowrap; } .qb__version small { color: var(--text-2); font-size: var(--text-sm); white-space: nowrap; } .qb__version > span { display: inline-flex; align-items: center; gap: 8px; color: var(--text-2); font-size: var(--text-sm); }
.qb__version small button:disabled { opacity: 0.45; cursor: not-allowed; }
.qb__version small button { margin-left: 10px; padding: 0; border: 0; background: none; color: var(--accent-text); font: inherit; cursor: pointer; }
header { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 10px; } header :deep(.u-input) { width: 200px; }
h3 { font-size: var(--text-md); font-weight: 650; } h3 span { margin-left: 6px; color: var(--text-3); font-weight: 400; }
.qb__models { display: flex; flex-wrap: wrap; align-content: flex-start; gap: 6px; height: 180px; overflow: auto; }
.qb__models span { height: 24px; padding: 0 9px; border-radius: var(--radius-sm); background: var(--surface-2); color: var(--text-2); font-size: var(--text-sm); line-height: 24px; } .qb__models p { margin: auto; color: var(--text-3); font-size: var(--text-sm); }
.qb__version .t-warn { color: var(--warn); } .qb__wait { height: 296px; display: grid; place-items: center; color: var(--text-3); }
</style>
