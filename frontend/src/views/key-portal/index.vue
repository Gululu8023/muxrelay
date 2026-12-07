<script setup lang="ts">
import { useAuthStore } from '@/stores/modules/auth'
import KeyGate from './KeyGate.vue'
import KeyUsageDashboard from './KeyUsageDashboard.vue'
const auth = useAuthStore()
</script>
<template>
  <!-- 门禁通过后才挂载查询组件；退出或身份切换会卸载数据并取消进行中的请求。 -->
  <KeyUsageDashboard v-if="auth.session?.role === 'key'" />
  <KeyGate v-else />
</template>
