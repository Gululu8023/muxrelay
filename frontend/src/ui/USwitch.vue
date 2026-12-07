<script setup lang="ts">
defineProps<{ label: string, disabled?: boolean }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <button
    type="button" role="switch" class="u-sw" :class="{ 'is-on': model }"
    :aria-checked="model" :aria-label="label" :disabled="disabled" @click="model = !model"
  >
    <span class="u-sw__thumb" />
  </button>
</template>

<style scoped>
.u-sw {
  position: relative; width: 36px; height: 20px; padding: 0; border: 0; border-radius: var(--radius-pill);
  background: var(--line-strong); cursor: pointer; transition: background var(--dur) var(--ease); flex: none;
}
.u-sw.is-on { background: var(--accent); }
.u-sw:disabled { opacity: 0.4; cursor: not-allowed; }
.u-sw:disabled:not(.is-on) { background: var(--line); }
.u-sw__thumb {
  position: absolute; top: 2px; left: 2px; width: 16px; height: 16px; border-radius: 50%;
  background: #fff; box-shadow: 0 1px 2px rgb(0 0 0 / 25%); transition: transform var(--dur) var(--ease);
}
.u-sw.is-on .u-sw__thumb { transform: translateX(16px); }
</style>
