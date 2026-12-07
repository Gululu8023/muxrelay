<script setup lang="ts">
/** 枚举胶囊：分组、来源、传输等枚举值统一用中性灰底胶囊，不带颜色。 */
defineProps<{ label?: string, title?: string }>()
</script>

<template>
  <span class="ec" :title="title"><slot>{{ label }}</slot></span>
</template>

<style scoped>
.ec { display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--radius-pill); background: var(--surface-2); color: var(--text-2); font-size: var(--text-xs); font-weight: 600; white-space: nowrap; }
</style>
