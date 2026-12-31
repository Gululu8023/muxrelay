<script setup lang="ts">
import { Copy } from '@lucide/vue'
import { t } from '@/i18n'
import { useToast } from '@/composables/useToast'
import { copyToClipboard } from '@/utils/clipboard'

/**
 * 点击复制的标识文本（ID、名称）。详情里不跳转，需要时复制到别处搜索。
 * 单行显示、超出截断，悬停看完整值，复制的始终是完整值；文字左对齐（按钮默认居中，换行时会错位）。
 */
const props = defineProps<{ text: string, label?: string }>()
const toast = useToast()
async function copy() {
  // 复制结果只通知状态，不把名称、标识或潜在敏感值带进通知历史。
  if (await copyToClipboard(props.text)) toast.push(t('console.copySuccess'), 'success', 1800)
  else toast.push(t('console.copyFailure'), 'danger')
}
</script>

<template>
  <button type="button" class="ct mono" :title="text" :aria-label="t('console.copy') + ' ' + text" @click="copy">
    <span class="ct__text">{{ label ?? text }}</span><Copy :size="12" class="ct__icon" />
  </button>
</template>

<style scoped>
.ct { display: inline-flex; align-items: center; gap: 6px; max-width: 100%; min-width: 0; padding: 0; border: 0; background: none; color: var(--text); font-size: inherit; text-align: left; cursor: pointer; }
.ct__text { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ct__icon { flex: none; }
.ct__icon { color: var(--text-3); opacity: 0; transition: opacity var(--dur-fast) var(--ease); }
.ct:hover .ct__icon, .ct:focus-visible .ct__icon { opacity: 1; }
</style>
