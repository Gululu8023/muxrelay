<script setup lang="ts">
import { computed } from 'vue'
import { UNotice } from '@/ui'
import { t } from '@/i18n'

/**
 * 失败原因：请求详情与网关错误详情共用。标题写原因、正文写处理建议；原始消息只在与建议不同时提供，并默认折叠，
 * 避免同一句话中英文各说一遍。notes 为补充事实（如预计可重试时间）。action 插槽放下一步的文字链接，
 * 紧跟在建议之后，说明具体动作，而不是独立的“管理”按钮。
 */
const props = defineProps<{ title: string, hint?: string | null, message?: string | null, notes?: (string | null | undefined)[] }>()
const raw = computed(() => props.message?.trim() || null)
// 没有处理建议时，原始消息就是正文；有建议且内容不同时才折叠提供原文。
const body = computed(() => props.hint || raw.value)
const showRaw = computed(() => !!props.hint && !!raw.value && raw.value !== props.hint.trim())
const visibleNotes = computed(() => (props.notes ?? []).filter((note): note is string => !!note))
</script>
<template>
  <section class="rf">
    <UNotice tone="danger" :title="title">{{ body }}<span v-if="$slots.action" class="rf__action"><slot name="action" /></span></UNotice>
    <p v-for="note in visibleNotes" :key="note" class="rf__note">{{ note }}</p>
    <details v-if="showRaw" class="rf__raw">
      <summary>{{ t('console.requests.rawMessage') }}</summary>
      <pre class="mono">{{ raw }}</pre>
    </details>
  </section>
</template>
<style scoped>
.rf { display: grid; gap: var(--space-2); }
.rf__note { margin: 0; font-size: var(--text-sm); color: var(--text-2); }
.rf__action { margin-left: var(--space-2); white-space: nowrap; }
.rf__raw summary { cursor: pointer; color: var(--text-2); font-size: var(--text-sm); }
.rf__raw pre { margin: var(--space-2) 0 0; padding: var(--space-3); white-space: pre-wrap; word-break: break-word; background: var(--surface-2); border-radius: var(--radius-md); font-size: var(--text-xs); }
</style>
