<script setup lang="ts">
import { CalendarClock, ChevronDown } from '@lucide/vue'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { UButton, UInput } from '@/ui'
import { RANGE_GROUPS, rangeLabel, useTimeRange } from '@/composables/useTimeRange'
import { t } from '@/i18n'
import type { TimeRange } from '@/composables/useTimeRange'
import { getTimeRange } from '@/api/modules/settings/system'
import { useRemoteData } from '@/composables/useRemoteData'
import { deploymentDateInput } from '@/utils/time'
import { operationError } from '@/utils/errors'

/**
 * 页头时间选择器：一个下拉按钮，按钮上写明当前范围（口径 + 边界）。
 * 浮层左栏是预设，按「滚动窗口 / 自然时间」分组；右栏是部署时区的自定义区间（到分钟）。
 * 点预设立即生效并关闭；自定义需要「应用」。点浮层外关闭。
 */
const { range, customRange, query } = useTimeRange()
const { data: bounds, error: rangeError, refresh: refreshBounds } = useRemoteData(signal => getTimeRange(query.value, { signal, silent: true }))
const open = ref(false)
const root = ref<HTMLElement | null>(null)
const label = computed(() => rangeLabel(bounds.value))
const from = ref('')
const to = ref('')
const applying = ref(false), applyError = ref('')
let controller: AbortController | undefined
const error = computed(() => {
  // 这里只检查输入顺序；实际时间点由服务端按部署时区解析。
  const start = Date.parse(from.value + 'Z'), end = Date.parse(to.value + 'Z')
  return !Number.isFinite(start) || !Number.isFinite(end) || end <= start ? t('console.time.invalid') : ''
})

function toggle() {
  if (open.value) { close(); return }
  from.value = deploymentDateInput(customRange.value.from)
  to.value = deploymentDateInput(customRange.value.to)
  applyError.value = ''
  open.value = true
}
function close() {
  controller?.abort()
  applying.value = false
  open.value = false
}
function pick(v: TimeRange) {
  range.value = v
  close()
}
async function apply() {
  if (applying.value || error.value || !from.value || !to.value)
    return
  controller?.abort(); controller = new AbortController()
  const signal = controller.signal
  applying.value = true; applyError.value = ''
  try {
    const resolved = await getTimeRange({ startTime: from.value, endTime: to.value }, { signal, silent: true })
    if (signal.aborted) return
    customRange.value = { from: Date.parse(resolved.start), to: Date.parse(resolved.end) }
    range.value = 'custom'
    close()
  } catch (cause) { if (!signal.aborted) applyError.value = operationError(cause) }
  finally { if (!signal.aborted) applying.value = false }
}
function onDown(e: MouseEvent) {
  if (open.value && root.value && !root.value.contains(e.target as Node))
    close()
}
onMounted(() => document.addEventListener('mousedown', onDown))
onBeforeUnmount(() => { controller?.abort(); document.removeEventListener('mousedown', onDown) })
</script>

<template>
  <div ref="root" class="tr">
    <button type="button" class="tr__btn" :aria-expanded="open" aria-haspopup="dialog" @click="toggle">
      <CalendarClock :size="15" class="tr__ic" />
      <span class="tr__label">{{ label }}</span>
      <ChevronDown :size="14" class="tr__ic" />
    </button>
    <div v-if="open" class="tr__pop" role="dialog" :aria-label="t('console.time.title')">
      <div class="tr__presets">
        <div v-for="g in RANGE_GROUPS" :key="g.title" class="tr__group">
          <span class="tr__gt">{{ g.title }}</span>
          <button v-for="it in g.items" :key="it.value" type="button" class="tr__item" :class="{ 'is-on': range === it.value }" @click="pick(it.value)">{{ it.label }}</button>
        </div>
      </div>
      <div class="tr__custom">
        <span class="tr__gt">{{ t('console.time.custom') }}</span>
        <label>{{ t('console.time.start') }}<UInput v-model="from" type="datetime-local" :disabled="applying" :aria-label="t('console.time.start')" mono /></label>
        <label>{{ t('console.time.end') }}<UInput v-model="to" type="datetime-local" :disabled="applying" :aria-label="t('console.time.end')" mono /></label>
        <p v-if="rangeError" class="tr__err">{{ rangeError }} <UButton size="sm" @click="refreshBounds">{{ t('console.retry') }}</UButton></p>
        <p v-if="error" class="tr__err">{{ error }}</p>
        <p v-if="applyError" class="tr__err">{{ applyError }}</p>
        <div class="tr__act"><UButton size="sm" @click="close">{{ t('console.time.cancel') }}</UButton><UButton size="sm" variant="primary" :disabled="!!error" :loading="applying" @click="apply">{{ t('console.time.apply') }}</UButton></div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.tr { position: relative; }
.tr__btn { display: inline-flex; align-items: center; gap: 8px; box-sizing: border-box; height: var(--control-h); padding: 0 12px; border: 1px solid var(--line-strong); border-radius: var(--radius-md); background: var(--surface); color: var(--text); font: inherit; font-size: var(--text-sm); font-weight: 550; cursor: pointer; }
.tr__btn:hover { background: var(--surface-hover); }
.tr__btn[aria-expanded='true'] { border-color: var(--accent); }
.tr__ic { color: var(--text-3); }
/* 正文字体 + 等宽数字：不混用等宽字体，时间数字也不加粗 */
.tr__label { font-variant-numeric: tabular-nums; font-weight: 550; }
.tr__pop { position: absolute; right: 0; top: calc(100% + 6px); z-index: var(--z-overlay); display: grid; grid-template-columns: 180px 260px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); overflow: hidden; }
.tr__presets { display: grid; gap: var(--space-3); align-content: start; padding: var(--space-3); background: var(--surface-2); }
.tr__group { display: grid; gap: 2px; }
.tr__gt { padding: 0 8px 4px; font-size: var(--text-xs); font-weight: 600; color: var(--text-3); }
.tr__item { height: 30px; padding: 0 8px; border: 0; border-radius: var(--radius-sm); background: none; color: var(--text-2); font: inherit; font-size: var(--text-sm); text-align: left; cursor: pointer; }
.tr__item:hover { background: var(--surface-hover); color: var(--text); }
.tr__item.is-on { background: var(--accent-soft); color: var(--accent-text); font-weight: 600; }
.tr__custom { display: grid; gap: var(--space-2); align-content: start; padding: var(--space-3) var(--space-4); }
.tr__custom .tr__gt { padding: 0 0 2px; }
.tr__custom label { display: grid; gap: 4px; font-size: var(--text-sm); color: var(--text-2); font-weight: 550; }
.tr__tz { margin: 0; font-size: var(--fs-hint); color: var(--text-3); }
.tr__err { margin: 0; color: var(--danger); font-size: var(--fs-hint); }
.tr__act { display: flex; justify-content: flex-end; gap: var(--space-2); margin-top: var(--space-1); }
</style>
