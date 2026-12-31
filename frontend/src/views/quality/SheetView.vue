<script setup lang="ts">
import { computed } from 'vue'
import type { Sheet } from './present'
import ResultClassic from './ResultClassic.vue'
import ResultFingerprint from './ResultFingerprint.vue'
import ResultReasoning from './ResultReasoning.vue'

/** 主页面和检测记录详情共用，保证同一条结果在两处的版式一致。鹈鹕测试有对比等专用交互，单独处理。 */
const props = defineProps<{ sheet: Sheet }>()
const view = computed(() => props.sheet.project === 'dubias' ? ResultFingerprint : props.sheet.project === 'ccfingerprint' ? ResultReasoning : ResultClassic)
</script>

<template><component :is="view" :sheet="sheet" /></template>
