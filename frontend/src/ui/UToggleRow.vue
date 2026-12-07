<script setup lang="ts">
import USwitch from './USwitch.vue'

/**
 * 开关行：文字在左、开关在右，说明在文字下方。
 * 表单里的布尔项用它，不用「标签 + 开关」的横排表单行。
 */
defineProps<{ label: string, description?: string, disabled?: boolean }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <div class="u-toggle-row">
    <div class="u-toggle-row__text">
      <b>{{ label }}</b>
      <p v-if="description">{{ description }}</p>
    </div>
    <USwitch v-model="model" :label="label" :disabled="disabled" />
  </div>
</template>

<style scoped>
.u-toggle-row { display: flex; align-items: center; justify-content: space-between; gap: var(--space-4); padding: var(--space-3) 0; border-bottom: 1px solid var(--line); }
.u-toggle-row:last-child { border-bottom: 0; }
b { font-weight: 600; }
p { margin-top: 2px; font-size: var(--fs-desc); color: var(--text-2); }
</style>
