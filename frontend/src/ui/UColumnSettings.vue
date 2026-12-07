<script setup lang="ts">
import { Columns3, RotateCcw } from '@lucide/vue'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import UCheckbox from './UCheckbox.vue'
import UIconButton from './UIconButton.vue'
import { t } from '@/i18n'

/**
 * 列设置面板（全站列表统一）：两列复选框网格，标题旁显示「已选 / 总数」，底部「重置列」。
 * 所有列都可以隐藏，只有 locked 的列（通常是时间或名称这类标识列）固定显示、不可取消。
 * 面板 Teleport 到 body 并 fixed 定位，避免被表格容器裁切；点面板外关闭。
 * 选择状态由调用方持有（通常配合 useColumnVisibility 持久化到本地）。
 */
const props = defineProps<{ options: { key: string, label: string, checked: boolean, locked?: boolean }[] }>()
const emit = defineEmits<{ toggle: [key: string], reset: [] }>()

const open = ref(false)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const pos = ref({ top: 0, right: 0 })
const count = computed(() => props.options.filter(o => o.checked).length)

function toggleOpen() {
  const r = trigger.value?.getBoundingClientRect()
  if (r)
    pos.value = { top: r.bottom + 6, right: window.innerWidth - r.right }
  open.value = !open.value
}
function onDown(e: MouseEvent) {
  const t = e.target as Node
  if (open.value && !panel.value?.contains(t) && !trigger.value?.contains(t))
    open.value = false
}
onMounted(() => document.addEventListener('mousedown', onDown))
onBeforeUnmount(() => document.removeEventListener('mousedown', onDown))
</script>

<template>
  <span ref="trigger" class="ucs-trigger">
    <UIconButton :label="t('console.columns')" :pressed="open" @click="toggleOpen"><Columns3 :size="16" /></UIconButton>
  </span>
  <Teleport to="body">
    <div v-if="open" ref="panel" class="ucs" role="dialog" :aria-label="t('console.columns')" :style="{ top: `${pos.top}px`, right: `${pos.right}px` }">
      <header class="ucs__head"><b>{{ t('console.columns') }}</b><span class="mono">{{ count }}/{{ options.length }}</span></header>
      <div class="ucs__grid">
        <label v-for="o in options" :key="o.key" class="ucs__item" :class="{ 'is-locked': o.locked }" :title="o.locked ? t('console.fixedColumn') : undefined">
          <UCheckbox :label="o.label" :model-value="o.checked" :disabled="o.locked" @update:model-value="emit('toggle', o.key)" />
          <span>{{ o.label }}</span>
        </label>
      </div>
      <footer class="ucs__foot">
        <button type="button" class="ucs__reset" @click="emit('reset')"><RotateCcw :size="13" />{{ t('console.reset') }}</button>
      </footer>
    </div>
  </Teleport>
</template>

<style scoped>
.ucs-trigger { display: inline-flex; }
.ucs { position: fixed; z-index: var(--z-overlay); width: 320px; padding: var(--space-3); background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-md); box-shadow: var(--shadow-2); }
.ucs__head { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: var(--space-2); font-size: var(--text-sm); }
.ucs__head span { color: var(--text-3); font-size: var(--text-xs); }
.ucs__grid { display: grid; grid-template-columns: 1fr 1fr; gap: 2px var(--space-2); max-height: 50vh; overflow: auto; }
.ucs__item { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 6px; border-radius: var(--radius-sm); font-size: var(--text-sm); cursor: pointer; }
.ucs__item:hover { background: var(--surface-hover); }
.ucs__item.is-locked { cursor: default; color: var(--text-3); }
.ucs__foot { margin-top: var(--space-2); padding-top: var(--space-2); border-top: 1px solid var(--line); display: flex; justify-content: center; }
.ucs__reset { display: inline-flex; align-items: center; gap: 6px; border: 0; background: none; color: var(--text-2); font: inherit; font-size: var(--text-sm); cursor: pointer; }
.ucs__reset:hover { color: var(--text); }
</style>
