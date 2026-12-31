<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { ChevronDown, ChevronUp, Copy, Pencil } from '@lucide/vue'
import { useConfirm } from '@/composables/useConfirm'
import { t } from '@/i18n'
import { UButton } from '@/ui'
import { PROMPT_LIMIT, topicOf } from './drawing'
import type { Bench } from './useBench'
import { useCopy } from './useCopy'

/**
 * 绘图提示词。预设只读，编辑时复制为自定义，避免改动后的题目仍沿用预设名称。没有传入 bench 时用于检测记录，只能查看。
 * 高度随内容增加，最多四行，更长时可展开，展开后仍限制高度，保证下方始终能看到作品。
 * 题目在左侧的检测内容中选择，检测记录里没有选择栏，因此在这里显示题目名称。
 */
const props = defineProps<{ prompt: string, bench?: Bench }>()
const { confirm } = useConfirm(), { copy } = useCopy()
const editing = computed(() => props.bench?.s.topic === 'custom'), text = ref<HTMLElement>()
const expanded = ref(false), long = ref(false)
function measure() { const el = text.value; if (el && !expanded.value) long.value = el.scrollHeight > el.clientHeight + 1 || (!editing.value && props.prompt.includes('\n')) }
const watcher = new ResizeObserver(measure)
watch(text, (el, old) => { if (old) watcher.unobserve(old); if (el) watcher.observe(el) }, { flush: 'post' })
watch(() => props.bench?.s.topic, () => { expanded.value = false })
watch(() => [props.prompt, expanded.value], measure, { flush: 'post' })
onMounted(measure)
let disposed = false
onBeforeUnmount(() => { disposed = true; watcher.disconnect() })
// 选择自定义后直接进入输入状态
watch(editing, (value) => { if (value) void nextTick(() => text.value?.focus()) })
async function edit() {
  const s = props.bench!.s, prompt = props.prompt, account = s.account, model = s.model, custom = s.custom
  if (s.custom.trim() && s.custom.trim() !== prompt && !await confirm({ title: t('quality.replaceTitle'), message: t('quality.replaceMessage'), confirmText: t('quality.replace') })) return
  if (disposed || s.project !== 'drawing' || props.prompt !== prompt || s.account !== account || s.model !== model || s.custom !== custom) return
  s.custom = prompt
  props.bench!.draw('custom')
}
</script>

<template>
  <div class="dp">
    <div class="dp__box" :class="{ 'is-open': expanded, 'is-editing': bench && editing }">
      <b v-if="!bench">{{ t('quality.topic.' + topicOf(prompt)) }}</b>
      <textarea v-if="bench && editing" ref="text" v-model="bench.s.custom" :aria-label="t('quality.customPrompt')" :placeholder="t('quality.promptPlaceholder')" />
      <p v-else ref="text">{{ prompt }}</p>
      <footer>
        <small v-if="bench && editing" :class="{ 'is-warn': Array.from(prompt).length > PROMPT_LIMIT }">{{ Array.from(prompt).length }}/{{ PROMPT_LIMIT }} · {{ t('quality.drawPrivacy') }}</small>
        <div>
          <UButton v-if="long" size="sm" variant="ghost" @click="expanded = !expanded"><component :is="expanded ? ChevronUp : ChevronDown" :size="14" />{{ t(expanded ? 'quality.collapse' : 'quality.expand') }}</UButton>
          <UButton v-if="bench && !editing && !bench.comparing" size="sm" variant="ghost" :title="t('quality.editHint')" @click="edit"><Pencil :size="13" />{{ t('quality.edit') }}</UButton>
          <UButton size="sm" variant="ghost" :title="t('quality.copyPrompt')" :disabled="!prompt" @click="copy(prompt, 'quality.promptCopied')"><Copy :size="13" />{{ t('quality.copy') }}</UButton>
        </div>
      </footer>
    </div>
  </div>
</template>

<style scoped>
/* 只读时用底色与页面说明区分，编辑时才显示输入框样式，边框始终占位，切换时尺寸不变。--edge 为卡片左右边距，检测记录弹窗自带边距，会设为 0 */
.dp { flex: none; padding: var(--space-4) var(--edge, var(--space-5)) var(--space-3); }
.dp__box { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 16px; padding: 10px 8px 10px 14px; border: 1px solid transparent; border-radius: var(--radius-md); background: var(--surface-2); } .dp__box.is-editing { border-color: var(--line-strong); background: var(--surface); } .dp__box.is-editing:has(textarea:focus) { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
p, textarea { box-sizing: border-box; display: block; width: 100%; max-height: 88px; margin: 3px 0; padding: 0; border: 0; background: none; color: var(--text); font: inherit; line-height: 22px; white-space: pre-wrap; overflow-wrap: anywhere; overflow: hidden; }
textarea { field-sizing: content; min-height: 44px; outline: 0; resize: none; overflow: auto; } textarea::placeholder { color: var(--text-3); }
/* 收起时合并换行，四行内尽量多显示内容，展开后恢复原有分段 */
.dp__box:not(.is-open) p { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 4; line-clamp: 4; white-space: normal; }
.is-open :is(p, textarea) { max-height: 286px; overflow: auto; }
b { font-weight: 650; } small { color: var(--text-3); font-size: var(--text-sm); font-variant-numeric: tabular-nums; } small.is-warn { color: var(--warn); }
footer { display: flex; align-self: start; align-items: center; gap: 8px; min-height: 28px; } footer > div { display: flex; gap: 2px; margin-left: auto; }
.dp__box > b { grid-column: 1 / -1; margin-bottom: 4px; }
</style>
