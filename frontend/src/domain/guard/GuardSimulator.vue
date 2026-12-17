<script setup lang="ts">
import { ref, watch, onScopeDispose } from 'vue'
import { Play } from '@lucide/vue'
import { UButton, UField, UNotice, USelect } from '@/ui'
import { evaluateGuard } from '@/api/modules/guard'
import type { GuardAssessment } from '@/api/modules/guard'
import { operationError } from '@/utils/errors'
import { t } from '@/i18n'
import { actionLabel, actionTone, guardCategoryLabel, guardCoverageLabel, guardReasonLabel, guardRuleLabel, guardScanFailed, useGuardState } from './state'
import StatusText from '@/domain/shared/StatusText.vue'
const state = useGuardState()
const sample = ref(''), origin = ref('current_user'), result = ref<GuardAssessment | null>(null), evaluating = ref(false), evaluationError = ref('')
let controller: AbortController | undefined
// 结论属于提交时的样例和规则；编辑输入或刷新规则后不再展示旧结论。
watch([sample, origin, state.asOf], () => { controller?.abort(); result.value = null; evaluating.value = false; evaluationError.value = '' })
onScopeDispose(() => { controller?.abort(); sample.value = ''; result.value = null })
async function run() {
  if (evaluating.value) return
  if (!sample.value || new TextEncoder().encode(sample.value).length > 262144) { evaluationError.value = t('console.guard.sampleLimit'); return }
  controller?.abort(); controller = new AbortController(); const signal = controller.signal
  evaluating.value = true; evaluationError.value = ''; result.value = null
  try {
    // 试运行使用已保存的本地规则，不保存样例。
    const value = await evaluateGuard({ text: sample.value, origin: origin.value }, { signal, silent: true })
    if (!signal.aborted) result.value = value
  } catch (cause) { if (!signal.aborted) evaluationError.value = operationError(cause) }
  finally { if (!signal.aborted) evaluating.value = false }
}
</script>
<template>
  <!-- 弹窗内容：标题与说明由外层弹窗提供，这里只放输入、运行与结果 -->
  <div class="gs">
    <UField :label="t('console.guard.originLabel')" width="sm"><USelect v-model="origin" :aria-label="t('console.guard.originLabel')" :options="[{ label: t('console.guard.origin.current_user'), value: 'current_user' }, { label: t('console.guard.origin.system'), value: 'system' }, { label: t('console.guard.origin.history'), value: 'history' }, { label: t('console.guard.origin.tool_output'), value: 'tool_output' }]" /></UField>
    <UField :label="t('console.guard.v570ea553d3')" :hint="t('console.guard.vb0f0cb67c3')"><textarea v-model="sample" rows="6" maxlength="262144" class="mono go__area" :aria-label="t('console.guard.v570ea553d3')" /></UField>
    <div class="gs__run"><UButton variant="primary" :disabled="!sample.trim() || evaluating" :loading="evaluating" @click="run"><template #icon><Play :size="13" /></template>{{ t('console.guard.run') }}</UButton></div>
    <UNotice v-if="evaluationError" tone="danger">{{ evaluationError }}</UNotice>
    <div v-if="result" class="go__res">
      <div class="go__rh">
        <StatusText :tone="actionTone[result.action]">{{ actionLabel(result.action) }}</StatusText>
        <span v-if="result.mode === 'observe' && result.wouldAction !== 'allow' && !guardScanFailed(result)" class="faint">{{ t('console.guard.observedHint', { action: actionLabel(result.wouldAction) }) }}</span>
        <span v-if="!guardScanFailed(result)" :title="t('guardWorkflow.scoreHint')">{{ t('console.guard.score') }} {{ result.decisionScore }}</span>
        <span class="faint">{{ t('console.guard.coverageLabel') }} · {{ guardCoverageLabel(result) }}</span>
      </div>
      <p v-if="guardScanFailed(result)" class="faint">{{ guardReasonLabel(result.reasonCode) }}</p>
      <p v-else-if="!result.hits.length" class="faint">{{ t('console.guard.vafdf9f6481') }}</p>
      <ul v-else><li v-for="h in result.hits" :key="h.ruleId"><b>{{ guardRuleLabel({ id: h.ruleId, source: 'builtin' }) }}</b><span class="mono faint">{{ h.ruleId }} · {{ guardCategoryLabel(h.category) }}</span><span class="mono">{{ t('console.guard.hit.weight') }} {{ h.weight }} · {{ t('console.guard.hit.effectiveWeight') }} {{ h.effectiveWeight ?? '—' }}</span></li></ul>
    </div>
  </div>
</template>
<style scoped>
.gs { display: grid; gap: var(--space-3); }
.gs__run { display: flex; justify-content: flex-end; }
.go__area { width: 100%; padding: var(--space-3); background: var(--surface); color: var(--text); border: 1px solid var(--line-strong); border-radius: var(--radius-md); font-size: var(--text-xs); resize: vertical; }
.go__res { padding: var(--space-3); background: var(--surface-2); border-radius: var(--radius-md); display: grid; gap: var(--space-2); font-size: var(--text-sm); }
.go__rh { display: flex; align-items: center; gap: var(--space-3); flex-wrap: wrap; }
.go__res ul { margin: 0; padding: 0; list-style: none; }
.go__res li { display: flex; gap: var(--space-3); align-items: center; padding: 4px 0; }
.go__res li .mono:last-child { margin-left: auto; }
</style>
