<script setup lang="ts">
import { ChevronLeft, ChevronRight } from '@lucide/vue'
import { computed } from 'vue'
import USelect from './USelect.vue'
import { t } from '@/i18n'

/**
 * 分页：总数、每页条数、页码。页码在多页时折叠为「首页 … 当前附近 … 末页」。
 * 总数只有一页时仍显示总数，便于确认筛选结果规模。
 */
const props = withDefaults(defineProps<{ total: number, sizes?: number[], disabled?: boolean }>(), { sizes: () => [10, 20, 50, 100] })
const page = defineModel<number>('page', { required: true })
const pageSize = defineModel<number>('pageSize', { required: true })

const pages = computed(() => Math.max(1, Math.ceil(props.total / pageSize.value)))
const items = computed<(number | '…')[]>(() => {
  const n = pages.value
  if (n <= 7)
    return Array.from({ length: n }, (_, i) => i + 1)
  const cur = page.value
  const out: (number | '…')[] = [1]
  const lo = Math.max(2, cur - 1)
  const hi = Math.min(n - 1, cur + 1)
  if (lo > 2)
    out.push('…')
  for (let i = lo; i <= hi; i++)
    out.push(i)
  if (hi < n - 1)
    out.push('…')
  out.push(n)
  return out
})
const sizeOptions = computed(() => props.sizes.map(s => ({ label: t('console.perPage', { count: s }), value: String(s) })))
const sizeModel = computed({
  get: () => String(pageSize.value),
  set: (v: string) => {
    pageSize.value = Number(v)
    page.value = 1
  },
})
const from = computed(() => (props.total ? (page.value - 1) * pageSize.value + 1 : 0))
const to = computed(() => Math.min(props.total, page.value * pageSize.value))
</script>

<template>
  <nav class="u-pg" :aria-label="t('console.page')">
    <span class="u-pg__total faint">
      <template v-if="total"><span class="num">{{ from }}–{{ to }}</span> / {{ t('console.total', { count: total }) }}</template>
      <template v-else>{{ t('console.total', { count: 0 }) }}</template>
    </span>
    <div class="u-pg__ctrl">
      <USelect v-model="sizeModel" :options="sizeOptions" :disabled="disabled" :aria-label="t('console.pageSize')" />
      <button type="button" class="u-pg__btn" :aria-label="t('console.previous')" :disabled="disabled || page <= 1" @click="page--"><ChevronLeft :size="15" /></button>
      <template v-for="(it, i) in items" :key="i">
        <span v-if="it === '…'" class="u-pg__gap faint">…</span>
        <button v-else type="button" class="u-pg__btn num" :class="{ 'is-on': it === page }" :aria-current="it === page ? 'page' : undefined" :disabled="disabled" @click="page = it">{{ it }}</button>
      </template>
      <button type="button" class="u-pg__btn" :aria-label="t('console.next')" :disabled="disabled || page >= pages" @click="page++"><ChevronRight :size="15" /></button>
    </div>
  </nav>
</template>

<style scoped>
.u-pg { display: flex; align-items: center; gap: var(--space-3); padding: var(--space-2) var(--space-5); min-height: 48px; }
.u-pg__total { font-size: var(--text-sm); }
.u-pg__ctrl { display: flex; align-items: center; gap: 4px; margin-left: auto; }
.u-pg__ctrl :deep(select) { height: calc(var(--control-h) - 4px); margin-right: var(--space-2); font-size: var(--text-sm); }
.u-pg__btn {
  display: inline-grid; place-items: center; min-width: calc(var(--control-h) - 4px); height: calc(var(--control-h) - 4px); padding: 0 6px;
  border: 0; border-radius: var(--radius-md); background: none; color: var(--text-2); cursor: pointer; font-size: var(--text-sm);
}
.u-pg__btn:hover:not(:disabled) { background: var(--surface-hover); color: var(--text); }
.u-pg__btn.is-on { background: var(--accent-soft); color: var(--accent-text); font-weight: 650; }
.u-pg__btn:disabled { opacity: 0.4; cursor: not-allowed; }
.u-pg__gap { padding: 0 4px; }
</style>
