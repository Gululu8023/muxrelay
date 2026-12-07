<script setup lang="ts">
withDefaults(defineProps<{ width?: string, height?: string }>(), { width: '100%', height: '1em' })
</script>

<template>
  <span class="u-skel" :style="{ width, height }" aria-hidden="true" />
</template>

<style scoped>
.u-skel {
  display: inline-block; vertical-align: middle; border-radius: var(--radius-sm);
  background: linear-gradient(90deg, var(--surface-2), var(--surface-hover), var(--surface-2));
  background-size: 200% 100%; animation: shimmer 1.4s linear infinite;
}
@keyframes shimmer { to { background-position: -200% 0; } }
</style>
