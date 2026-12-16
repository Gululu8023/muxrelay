<script setup lang="ts">
import { computed } from 'vue'
import { UField, UInput, USegmented } from '@/ui'
import { t } from '@/i18n'
import PanelSection from '@/patterns/PanelSection.vue'
import { conclusionOptions } from './useGuardDisposition'
import type { GuardTriage } from './useGuardTriage'

/**
 * 详情正文末尾的“人工核查”分区：填写结论与说明，提交按钮在底栏。
 * 表单与上方只读的 DetailList 是两种内容，不沿用其宽标签列：用 UField 把标签放在控件正上方，
 * 结论与说明并排成一行（宽度不足时说明换行），与其他编辑弹窗的表单一致。结论只在可完成核查时出现，含义放在悬停说明里。
 */
const props = defineProps<{ triage: GuardTriage }>()
const options = computed(() => conclusionOptions.map(value => ({ value, label: t('guardWorkflow.' + value), title: t('guardWorkflow.conclusionHints.' + value) })))
const disabled = computed(() => props.triage.busy || props.triage.needsCheck)
</script>
<template>
  <PanelSection :title="t('guardWorkflow.triageSection')">
    <div class="gtf">
      <UField v-if="triage.actions.includes('resolve')" :label="t('guardWorkflow.conclusion')" class="gtf__conclusion">
        <USegmented v-model="triage.conclusion" :options="options" :aria-label="t('guardWorkflow.conclusion')" :disabled="disabled" />
      </UField>
      <UField :label="t('guardWorkflow.reason')" :error="triage.missing ? t('guardWorkflow.reasonRequired') : undefined" class="gtf__note">
        <UInput id="guard-triage-note" v-model="triage.note" :class="{ 'is-invalid': triage.missing }" :aria-label="t('guardWorkflow.reason')" :aria-invalid="triage.missing" maxlength="1000" :placeholder="triage.placeholder" :disabled="disabled" />
      </UField>
    </div>
    <small v-if="triage.message" class="gtf__error" role="alert">{{ triage.message }}</small>
  </PanelSection>
</template>
<style scoped>
.gtf { display: flex; flex-wrap: wrap; align-items: flex-start; gap: var(--space-3) var(--space-4); padding-top: var(--space-2); }
.gtf__conclusion { flex: none; }
.gtf__note { flex: 1 1 240px; }
/* 选项文案等长，统一最小宽度使各段等宽 */
.gtf__conclusion :deep(.u-seg__item) { min-width: 96px; justify-content: center; }
.gtf__note :deep(.u-input.is-invalid) { border-color: var(--danger); }
.gtf__error { display: block; margin-top: var(--space-2); color: var(--danger); font-size: var(--text-xs); }
</style>
