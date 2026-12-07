<script setup lang="ts">
/**
 * 记录详情的摘要条：一排关键数字（结果、耗时、费用等），放在 RecordDialog 的 summary 插槽。
 * 各项等分、竖线分隔；值为空时显示「—」，不补造。tone 用于强调异常值。
 */
defineProps<{ items: { label: string, value: string | null, tone?: 'ok' | 'warn' | 'danger', title?: string }[] }>()
</script>

<template>
  <dl class="rs">
    <div v-for="item in items" :key="item.label" class="rs__item">
      <dt>{{ item.label }}</dt>
      <dd class="mono" :class="item.tone ? `is-${item.tone}` : undefined" :title="item.title">{{ item.value ?? '—' }}</dd>
    </div>
  </dl>
</template>

<style scoped>
.rs { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); margin: 0; border: 1px solid var(--line); border-radius: var(--radius-md); background: var(--surface-2); }
.rs__item { min-width: 0; padding: var(--space-3) var(--space-4); }
.rs__item + .rs__item { border-left: 1px solid var(--line); }
dt { font-size: var(--text-xs); color: var(--text-3); white-space: nowrap; }
dd { margin: 4px 0 0; font-size: var(--text-lg); font-weight: 650; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
dd.is-ok { color: var(--ok); }
dd.is-warn { color: var(--warn); }
dd.is-danger { color: var(--danger); }
</style>
