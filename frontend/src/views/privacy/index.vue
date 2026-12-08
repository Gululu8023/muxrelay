<script setup lang="ts">
import { t } from '@/i18n'
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import ClaudeVeil from '@/domain/privacy/ClaudeVeil.vue'
import CodexPrivacy from '@/domain/privacy/CodexPrivacy.vue'
import PageHeader from '@/layout/PageHeader.vue'
import PageTabs from '@/patterns/PageTabs.vue'

/**
 * 隐私脱敏：限制发往上游的内容，与内容审查（判定请求是否被允许）是两件事。
 * 两个平台的机制不同，分成两个分区，而不是强行合并成一套表单：
 *  - Codex：管理员配置的请求改写规则，可新建、编辑、排序、停用，有出错策略
 *  - Claude：强制的 veil 隐私网关，只读展示状态与规则
 */
const route = useRoute()
const router = useRouter()
type Tab = 'codex' | 'claude'
const tab = computed<Tab>({
  get: () => (route.query.tab === 'claude' ? 'claude' : 'codex'),
  set: v => void router.replace({ query: { tab: v } }),
})
</script>

<template>
  <div class="page-fill">
    <PageHeader :title="t('console.privacy.title')" :description="t('console.privacy.description')" />
    <PageTabs v-model="tab" :items="[{ value: 'codex', label: t('console.privacy.codex') }, { value: 'claude', label: t('console.privacy.claude') }]" />
    <div class="pv__body">
      <!-- 用 v-show 而不是 v-if：Codex 的草稿是组件内状态，v-if 切到 Claude 分区会销毁组件、未保存的修改静默丢失
           （离开页面的确认只拦路由跳转，拦不住同页分区切换） -->
      <CodexPrivacy v-show="tab === 'codex'" :active="tab === 'codex'" />
      <ClaudeVeil v-show="tab === 'claude'" :active="tab === 'claude'" />
    </div>
  </div>
</template>

<style scoped>
.pv__body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
</style>
