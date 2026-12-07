<script setup lang="ts">
import { ChevronDown } from '@lucide/vue'
import { ref, useId } from 'vue'
import { t } from '@/i18n'

/**
 * 隐私脱敏两个分区共用的状态条：单行，左侧是状态与全局设置（默认插槽），右侧是操作（actions 插槽）。
 * 两个分区高度一致，切换时页面不跳动，规则列表占满其余高度。
 * 可选的 details 插槽承载排查时才看的只读信息（版本、指纹、累计次数等），点「运行详情」在条下方就地展开；
 * 默认收起、不记忆。不用悬停弹层（含复制操作、需要边看边核对），也不用模态弹窗（只为查看太重）。
 * 插槽内容可用 .ps-kv（<i> 标签 + <b> 值，值可加 is-warn / is-danger）；展开区放 ExpandColumns + ExpandSection，
 * 与表格行展开同一底色与白底面板，键值列表用 .ps-dl。
 */
const open = ref(false)
const id = useId()
</script>

<template>
  <section class="ps">
    <div class="ps__bar">
      <slot />
      <span class="ps__actions">
        <slot name="actions" />
        <button v-if="$slots.details" type="button" class="ps__toggle" :class="{ 'is-open': open }" :aria-expanded="open" :aria-controls="id" @click="open = !open">
          {{ t('console.privacy.details') }}<ChevronDown :size="14" />
        </button>
      </span>
    </div>
    <div v-if="$slots.details && open" :id="id" class="ps__details"><slot name="details" /></div>
  </section>
</template>

<style scoped>
.ps { flex: none; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-1); }
.ps__bar { display: flex; align-items: center; flex-wrap: wrap; gap: var(--space-2) var(--space-6); min-height: 56px; padding: var(--space-2) var(--pad-card); font-size: var(--text-sm); }
.ps__actions { margin-left: auto; display: inline-flex; align-items: center; gap: var(--space-3); }
.ps__toggle { display: inline-flex; align-items: center; gap: 4px; height: 28px; padding: 0 10px; border: 0; border-radius: var(--radius-md); background: none; color: var(--text-2); font-size: var(--text-sm); font-weight: 600; cursor: pointer; }
.ps__toggle:hover { background: var(--surface-hover); color: var(--text); }
.ps__toggle svg { transition: transform var(--dur-fast) var(--ease); }
.ps__toggle.is-open svg { transform: rotate(180deg); }
.ps__details { padding: var(--space-4) var(--pad-card); border-top: 1px solid var(--line); background: var(--expand-bg); border-radius: 0 0 var(--radius-lg) var(--radius-lg); }

</style>

<!-- 插槽辅助类：插槽内容的深层元素不走 scoped 改写，类名以 ps- 前缀保证唯一 -->
<style>
/* 状态条上的键值：标签弱、值强，同一行 */
.ps-kv { display: inline-flex; align-items: baseline; gap: 8px; white-space: nowrap; }
.ps-kv > i { font-style: normal; color: var(--text-3); }
.ps-kv > b { font-weight: 650; color: var(--text); }
.ps-kv > b.is-warn { color: var(--warn); }
.ps-kv > b.is-danger { color: var(--danger); }

/* 展开区面板内的键值：标签列按内容宽、值列自适应；长值由调用方截断显示、复制完整值，行高固定不被撑高 */
.ps-dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); align-items: center; gap: 8px var(--space-4); margin: 0; font-size: var(--text-sm); }
.ps-dl dt { display: inline-flex; align-items: center; gap: 4px; color: var(--text-3); }
.ps-dl dd { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 6px; min-width: 0; margin: 0; color: var(--text); }
</style>
