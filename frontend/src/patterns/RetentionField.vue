<script setup lang="ts">
import { computed } from 'vue'
import { UInput, USegmented } from '@/ui'
import { t } from '@/i18n'

/**
 * 保留期两段式控件：保留 N 天 / 长期保留。
 * 提交值为 0 到 max，0 表示长期保留；界面不暴露「0 是最大值」这个约定，避免被理解成「不保留」。
 * 长期保留时在天数框的位置显示提示，控件总高度不变（设置行高度统一）。
 */
const props = defineProps<{ max: number, label: string }>()
const model = defineModel<number>({ required: true })

const mode = computed<'days' | 'forever'>({
  get: () => (model.value === 0 ? 'forever' : 'days'),
  set: (v) => { model.value = v === 'forever' ? 0 : Math.min(props.max, Math.max(1, model.value || 30)) },
})
const days = computed({
  get: () => String(model.value || ''),
  set: (v: string) => { model.value = Math.min(props.max, Math.max(1, Math.round(Number(v)) || 1)) },
})
</script>

<template>
  <div class="rf">
    <div class="rf__row">
      <USegmented v-model="mode" size="sm" :aria-label="t('console.settings.retentionMode', { label })" :options="[{ label: t('console.settings.keepDays'), value: 'days' }, { label: t('console.settings.forever'), value: 'forever' }]" />
      <div v-if="mode === 'days'" class="rf__num"><UInput v-model="days" type="number" :aria-label="t('console.settings.retentionDays', { label })" mono><template #suffix><span class="faint">{{ t('console.settings.maxDays', { max }) }}</span></template></UInput></div>
      <span v-else class="rf__num rf__forever">{{ t('console.settings.foreverHint') }}</span>
    </div>
  </div>
</template>

<style scoped>
.rf { display: grid; gap: var(--space-2); justify-items: end; }
.rf__row { display: flex; align-items: center; gap: var(--space-3); }
.rf__num { width: 170px; }
.rf__forever { display: inline-flex; align-items: center; height: var(--control-h); color: var(--warn); font-size: var(--text-xs); }
</style>
