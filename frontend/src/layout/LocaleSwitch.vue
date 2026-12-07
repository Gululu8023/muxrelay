<script setup lang="ts">
import { Check, Languages } from '@lucide/vue'
import { computed } from 'vue'
import { UIconButton, UMenu } from '@/ui'
import type { MenuItem } from '@/ui'
import { i18n, setLocale, t } from '@/i18n'
import type { Locale } from '@/i18n'

// 语言名用各自语言书写，切换前后都能认出目标语言，因此不走翻译。
const LOCALES: { value: Locale, label: string }[] = [{ value: 'zh-CN', label: '简体中文' }, { value: 'en', label: 'English' }]
const items = computed<MenuItem[]>(() => LOCALES.map(({ value, label }) => ({ key: value, label, icon: i18n.global.locale.value === value ? Check : undefined })))
</script>
<template>
  <UMenu :items="items" align="start" @select="key => setLocale(key as Locale)">
    <template #trigger="{ toggle, open }"><UIconButton :label="t('common.language')" :pressed="open" @click="toggle"><Languages :size="16" /></UIconButton></template>
  </UMenu>
</template>
