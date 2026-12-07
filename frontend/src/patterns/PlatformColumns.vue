<script setup lang="ts">
import ProviderMark from '@/domain/shared/ProviderMark.vue'

/**
 * 分平台的设置左右并排：左 OpenAI、右 Anthropic，各自一列 SettingRow，列头是平台标识。
 * 取代卡片内的平台切换：两边一起看、直接对比，也没有「切过去才发现另一边改过」的隐藏状态。
 * 列头右侧可放该平台专属的操作（插槽 openai-actions / anthropic-actions）。
 * 两列行数不同时短的一列下方留白，与设置行网格的占位规则一致。容器窄于 1100px 时上下排列。
 */
</script>

<template>
  <div class="pc-wrap">
    <div class="pc">
      <section class="pc__col">
        <header class="pc__head"><ProviderMark provider="openai" :size="20" /><span class="pc__actions"><slot name="openai-actions" /></span></header>
        <slot name="openai" />
      </section>
      <section class="pc__col">
        <header class="pc__head"><ProviderMark provider="anthropic" :size="20" /><span class="pc__actions"><slot name="anthropic-actions" /></span></header>
        <slot name="anthropic" />
      </section>
    </div>
  </div>
</template>

<style scoped>
.pc-wrap { container-type: inline-size; }
.pc { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); }
.pc__col { min-width: 0; }
.pc__col + .pc__col { border-left: 1px solid var(--line); }
.pc__head { display: flex; align-items: center; justify-content: space-between; gap: var(--space-2); min-height: 44px; padding: var(--space-2) var(--pad-card); background: var(--surface-2); font-size: var(--text-sm); }
.pc__actions { display: inline-flex; gap: var(--space-2); }
.pc__col > :deep(.sr) { border-top: 1px solid var(--line); }
@container (max-width: 1100px) {
  .pc { grid-template-columns: 1fr; }
  .pc__col + .pc__col { border-left: 0; border-top: 1px solid var(--line); }
}
</style>
