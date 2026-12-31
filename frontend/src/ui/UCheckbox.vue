<script setup lang="ts">
import { Check, Minus } from '@lucide/vue'

defineProps<{ indeterminate?: boolean, label: string, disabled?: boolean }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <label class="u-cb" :title="label">
    <input v-model="model" type="checkbox" :aria-label="label" :indeterminate="indeterminate" :disabled="disabled" @click.stop>
    <span class="u-cb__box" :class="{ 'is-on': model || indeterminate }" aria-hidden="true">
      <Minus v-if="indeterminate && !model" :size="12" :stroke-width="3" />
      <Check v-else-if="model" :size="12" :stroke-width="3" />
    </span>
  </label>
</template>

<style scoped>
.u-cb { position: relative; display: inline-grid; place-items: center; cursor: pointer; }
input { position: absolute; inset: 0; opacity: 0; margin: 0; cursor: pointer; }
input:disabled { cursor: not-allowed; }
.u-cb__box {
  display: grid; place-items: center; width: 16px; height: 16px; border-radius: calc(var(--radius-sm) + 1px);
  border: 1.5px solid var(--line-strong); background: var(--surface); color: var(--accent-contrast);
  transition: background var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease);
}
.u-cb__box.is-on { background: var(--accent); border-color: var(--accent); }
input:focus-visible + .u-cb__box { outline: 2px solid var(--focus-ring); outline-offset: 2px; }
</style>
