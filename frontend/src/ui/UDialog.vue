<script setup lang="ts">
import { X } from '@lucide/vue'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import UIconButton from './UIconButton.vue'
import { t } from '@/i18n'

/**
 * 模态对话框。规格固定，页面不得自定宽度：
 *   sm 440 确认与简单提示 · md 560 常规表单 · lg 720 宽表单 · xl 880 详情与编辑器 · doc 1080 带目录的说明文档
 * 头部与底部固定，只有正文滚动；高度上限为视口的 85%。
 * stable 仅用于连续浏览记录和结构固定的统计面板，普通表单随字段增减自然调整。
 * top 用于叠在其他弹窗之上的确认层：层级更高，并在捕获阶段独占 Esc，避免下层弹窗同时收到关闭。
 */
const props = withDefaults(defineProps<{ open: boolean, title: string, description?: string, size?: 'sm' | 'md' | 'lg' | 'xl' | 'doc', top?: boolean, stable?: boolean, scrollKey?: string | number | null }>(), { size: 'md' })
const emit = defineEmits<{ close: [] }>()
const panel = ref<HTMLElement | null>(null)
const body = ref<HTMLElement | null>(null)
watch(() => props.scrollKey, () => {
  if (body.value) body.value.scrollTop = 0
}, { flush: 'post' })
const WIDTHS = { sm: '440px', md: '560px', lg: '720px', xl: '880px', doc: '1080px' } as const
const width = computed(() => WIDTHS[props.size])

function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape')
    return
  if (props.top)
    e.stopImmediatePropagation()
  emit('close')
}
const listen = () => window.addEventListener('keydown', onKey, props.top)
const unlisten = () => window.removeEventListener('keydown', onKey, props.top)

watch(() => props.open, async (v) => {
  if (v) {
    listen()
    await nextTick()
    panel.value?.focus()
  }
  else {
    unlisten()
  }
}, { immediate: true })
onBeforeUnmount(unlisten)
</script>

<template>
  <Teleport to="body">
    <Transition name="u-dialog">
      <div v-if="open" class="u-dialog__scrim" :class="{ 'is-top': top }" @mousedown.self="emit('close')">
        <div ref="panel" class="u-dialog" :class="{ 'is-stable': stable, 'is-lg': size === 'lg' }" role="dialog" aria-modal="true" :aria-label="title" tabindex="-1" :style="{ width }">
          <header class="u-dialog__head">
            <div class="u-dialog__titles">
              <div class="u-dialog__title-row">
                <h2>{{ title }}</h2>
                <slot name="title-extra" />
              </div>
              <p v-if="description">{{ description }}</p>
            </div>
            <div class="u-dialog__head-actions">
              <slot name="head-actions" />
              <UIconButton :label="t('console.close')" @click="emit('close')"><X :size="16" /></UIconButton>
            </div>
          </header>
          <div ref="body" class="u-dialog__body"><slot /></div>
          <footer v-if="$slots.footer" class="u-dialog__foot"><slot name="footer" /></footer>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.u-dialog__scrim {
  position: fixed; inset: 0; z-index: var(--z-overlay); display: grid; grid-template-columns: minmax(0, 1fr); place-items: center;
  background: var(--scrim); padding: var(--space-4);
}
.u-dialog__scrim.is-top { z-index: calc(var(--z-overlay) + 1); }
.u-dialog {
  max-width: 100%; max-height: 85vh; display: flex; flex-direction: column; outline: 0; container-type: inline-size;
  background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-2);
}
.u-dialog__head { flex: none; display: flex; align-items: flex-start; justify-content: space-between; gap: var(--space-3); padding: var(--space-4) var(--space-4) var(--space-3); border-bottom: 1px solid var(--line); }
.u-dialog__titles { min-width: 0; }
.u-dialog__title-row { display: flex; align-items: center; gap: var(--space-2); flex-wrap: wrap; }
.u-dialog__head-actions { display: flex; align-items: center; gap: var(--space-2); flex: none; }
h2 { font-size: var(--text-lg); font-weight: 650; line-height: 1.35; }
p { margin-top: 2px; color: var(--text-2); font-size: var(--fs-desc); }
.u-dialog__body { flex: 1; min-height: 0; overflow: auto; padding: var(--space-4); }
.u-dialog.is-stable { height: 780px; }
.u-dialog.is-stable.is-lg { height: 640px; }
.is-stable .u-dialog__body { scrollbar-gutter: stable; }
.is-stable .u-dialog__titles { overflow-wrap: anywhere; }
@container (max-width: 520px) {
  .is-stable .u-dialog__head { flex-direction: column-reverse; gap: var(--space-2); }
  .is-stable .u-dialog__head-actions { align-self: flex-end; }
}
.u-dialog__foot { flex: none; display: flex; align-items: center; justify-content: flex-end; gap: var(--space-2); padding: var(--space-3) var(--space-4); border-top: 1px solid var(--line); }
.u-dialog-enter-active, .u-dialog-leave-active { transition: opacity var(--dur) var(--ease); }
.u-dialog-enter-active .u-dialog, .u-dialog-leave-active .u-dialog { transition: transform var(--dur) var(--ease); }
.u-dialog-enter-from, .u-dialog-leave-to { opacity: 0; }
.u-dialog-enter-from .u-dialog, .u-dialog-leave-to .u-dialog { transform: translateY(8px) scale(0.98); }
</style>
