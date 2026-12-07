<script setup lang="ts">
/** 面板内的分段：小标题加内容，可带右侧操作。用于行内展开区和详情弹窗。 */
defineProps<{ title: string }>()
</script>

<template>
  <section class="ps">
    <header>
      <h4>{{ title }}</h4>
      <div v-if="$slots.actions" class="ps__actions"><slot name="actions" /></div>
    </header>
    <slot />
  </section>
</template>

<style scoped>
.ps { min-width: 0; }
header { display: flex; align-items: center; min-height: 24px; margin-bottom: var(--space-2); }
h4 { margin: 0; font-size: var(--fs-section); font-weight: var(--fw-title); color: var(--text-2); }
.ps__actions { margin-left: auto; display: flex; gap: var(--space-2); }
</style>
