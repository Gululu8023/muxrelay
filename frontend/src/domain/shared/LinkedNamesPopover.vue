<script setup lang="ts">
import { ref } from 'vue'
import { UButton, UPopover } from '@/ui'
import { getProxyAccounts } from '@/api/modules/proxies'
import { accountLabel } from '@/domain/account/accountLabel'
import { getApiKeys } from '@/api/modules/keys'
import { useRemoteData } from '@/composables/useRemoteData'
import { formatNumber, t } from '@/i18n'

const props = defineProps<{ kind: 'proxy' | 'group', id: string, count: number, title: string }>()
const emit = defineEmits<{ manage: [] }>()
const active = ref(false), page = ref(1)
// 名单只在打开浮层后读取，成员筛选与分页由服务端完成。
const { data, loading, error, refresh } = useRemoteData(async signal => {
  if (!active.value) return null
  const options = { signal, silent: true }
  if (props.kind === 'proxy') {
    const result = await getProxyAccounts({ proxyId: props.id, page: page.value, pageSize: 20 }, options)
    return { items: result.items.map(account => ({ id: account.id, name: accountLabel(account) })), total: result.page.total }
  }
  const result = await getApiKeys({ groupId: props.id, page: page.value, pageSize: 20 }, options)
  return { items: result.items, total: result.total }
})
</script>

<template>
  <UPopover v-if="count" @opened="active = true">
    <template #trigger><span class="mono" tabindex="0">{{ formatNumber(count) }}</span></template>
    <div class="ln">
      <b>{{ title }}</b>
      <span v-if="loading" class="faint">{{ t('console.loading') }}</span>
      <template v-else-if="error"><span>{{ error }}</span><UButton size="sm" @click="refresh">{{ t('console.retry') }}</UButton></template>
      <template v-else><span v-for="item in data?.items" :key="item.id">{{ item.name }}</span><span v-if="!data?.items.length" class="faint">{{ t('console.none') }}</span></template>
      <div v-if="(data?.total ?? count) > 20" class="ln__pages"><UButton size="sm" variant="ghost" :disabled="loading || page === 1" @click="page--">{{ t('console.previous') }}</UButton><span class="mono">{{ page }}</span><UButton size="sm" variant="ghost" :disabled="loading || page * 20 >= (data?.total ?? count)" @click="page++">{{ t('console.next') }}</UButton></div>
      <UButton v-if="kind === 'proxy'" size="sm" variant="ghost" @click="emit('manage')">{{ t('console.proxy.accounts') }}</UButton>
    </div>
  </UPopover>
  <span v-else class="mono faint">0</span>
</template>

<style scoped>
.ln { display: grid; gap: 4px; max-height: 220px; overflow: auto; }
.ln__pages { display: flex; align-items: center; gap: 4px; }
</style>
