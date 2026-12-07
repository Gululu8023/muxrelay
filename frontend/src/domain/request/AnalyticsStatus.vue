<script setup lang="ts">
import type { AnalyticsMetadata } from '@/api/modules/analytics'
import { UNotice } from '@/ui'
import { t } from '@/i18n'
defineProps<{ value?: AnalyticsMetadata }>()
</script>
<template>
  <UNotice v-if="value && value.state !== 'ready'" tone="warn">{{ t('console.requests.analytics.' + value.state) }} · {{ t('console.requests.analyticsLag', { seconds: value.lagSeconds }) }}</UNotice>
</template>
