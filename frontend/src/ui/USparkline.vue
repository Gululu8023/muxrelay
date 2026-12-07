<script setup lang="ts">
import { computed } from 'vue'

/** 迷你趋势线：颜色取 CSS 变量，随主题和强调色变化。 */
const props = withDefaults(defineProps<{ points: number[], color?: string, height?: number }>(), { color: 'var(--accent)', height: 28 })

const W = 120
const path = computed(() => {
  const p = props.points
  if (p.length < 2)
    return { line: '', area: '' }
  const min = Math.min(...p)
  const max = Math.max(...p)
  const span = max - min || 1
  const pad = 2
  const pts = p.map((v, i) => `${((i * W) / (p.length - 1)).toFixed(1)},${(props.height - pad - ((v - min) / span) * (props.height - pad * 2)).toFixed(1)}`)
  return { line: pts.join(' '), area: `0,${props.height} ${pts.join(' ')} ${W},${props.height}` }
})
</script>

<template>
  <svg class="u-spark" :viewBox="`0 0 ${W} ${height}`" preserveAspectRatio="none" :style="{ height: `${height}px` }" aria-hidden="true">
    <polygon :points="path.area" :style="{ fill: color }" opacity="0.12" />
    <polyline :points="path.line" fill="none" :style="{ stroke: color }" stroke-width="1.6" stroke-linejoin="round" stroke-linecap="round" vector-effect="non-scaling-stroke" />
  </svg>
</template>

<style scoped>
.u-spark { display: block; width: 100%; }
</style>
