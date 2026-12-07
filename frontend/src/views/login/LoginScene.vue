<script setup lang="ts">
import { SquareTerminal } from '@lucide/vue'
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import ProviderMark from '@/domain/shared/ProviderMark.vue'

/**
 * 登录页的路由场景：「客户端 → 网关 → 上游」铺满整页，登录卡片就是中间的网关节点。
 * 客户端散落在卡片左侧的不同位置（左上、标题上方、左缘、左下、底部），有的水平出发、有的先向下或向上，
 * 表达「请求从各处、各个方向来」，最后都汇入卡片左侧的端口；卡片右侧分出两条线到 OpenAI 与 Anthropic。
 * 节点不垫背景卡片：一个带环的源点 + 图标、名称、等宽协议名，只有登录卡片是实体。
 * 线条端点要贴住卡片边缘，所以按实际像素计算：监听容器与卡片尺寸（ResizeObserver），用像素坐标重画；
 * 客户端位置用「卡片左侧区域」的比例给出，标题区（左中部）四周留空，避免线条穿过文字。
 * 卡片右侧放不下平台节点时（< 200px），右侧整组不画。
 * 纯装饰、纯静态文案（协议名、端点路径），不含任何运行数据；「减少动态效果」时不显示光点。
 */
const props = defineProps<{ anchor: HTMLElement | null }>()

const root = ref<HTMLElement | null>(null)
const box = ref({ w: 0, h: 0, l: 0, t: 0, r: 0, b: 0 })
function measure() {
  const el = root.value
  const a = props.anchor
  if (!el || !a)
    return
  const s = el.getBoundingClientRect()
  const c = a.getBoundingClientRect()
  box.value = { w: s.width, h: s.height, l: c.left - s.left, t: c.top - s.top, r: c.right - s.left, b: c.bottom - s.top }
}
let ro: ResizeObserver | null = null
onMounted(() => {
  ro = new ResizeObserver(measure)
  if (root.value)
    ro.observe(root.value)
  measure()
})
watch(() => props.anchor, (a) => {
  if (a && ro)
    ro.observe(a)
  measure()
})
onBeforeUnmount(() => ro?.disconnect())

/**
 * 客户端：fx 为卡片左侧区域宽度的比例，fy 为页面高度的比例；
 * dir：h = 水平出发，late = 水平走到靠近卡片才转弯（从标题上方绕过，不穿过文字），down / up = 先向下 / 向上再转向卡片；label：名称放在源点上方或下方（避开线条的出发方向）；
 * port：接入卡片左侧的第几个端口（自上而下），按来源方位分配以减少交叉。
 */
const CLIENTS = [
  { name: 'Claude Code', proto: 'messages · sse', fx: 0.8, fy: 0.09, dir: 'down', label: 'above', port: 0 },
  { name: 'Codex CLI', proto: 'responses · ws', fx: 0.05, fy: 0.17, dir: 'late', label: 'above', port: 1 },
  { name: 'Cursor', proto: 'chat · sse', fx: 0.03, fy: 0.7, dir: 'h', label: 'above', port: 2 },
  { name: 'Python SDK', proto: 'responses · http', fx: 0.66, fy: 0.86, dir: 'up', label: 'below', port: 3 },
  { name: 'VS Code', proto: 'messages · sse', fx: 0.2, fy: 0.9, dir: 'h', label: 'above', port: 4 },
] as const
const PROVIDERS = [
  { provider: 'openai' as const, name: 'OpenAI', path: '/v1/responses' },
  { provider: 'anthropic' as const, name: 'Anthropic', path: '/claude/v1/messages' },
]
/** 水平出发、水平进入：两个控制点都在水平方向 */
const hCurve = (x1: number, y1: number, x2: number, y2: number) => {
  const k = (x2 - x1) * 0.5
  return `M${x1} ${y1} C${x1 + k} ${y1} ${x2 - k} ${y2} ${x2} ${y2}`
}
/** 水平出发、晚转弯：保持在出发高度走到靠近卡片再下降，用于从标题上方绕过的线 */
const lateCurve = (x1: number, y1: number, x2: number, y2: number) =>
  `M${x1} ${y1} C${x1 + (x2 - x1) * 0.8} ${y1} ${x2 - (x2 - x1) * 0.12} ${y2} ${x2} ${y2}`
/** 竖直出发、水平进入：先沿竖直方向走一段，再转向卡片端口 */
const vCurve = (x1: number, y1: number, x2: number, y2: number) =>
  `M${x1} ${y1} C${x1} ${y1 + (y2 - y1) * 0.85} ${x2 - (x2 - x1) * 0.45} ${y2} ${x2} ${y2}`

const scene = computed(() => {
  const { w, h, l, t, r, b } = box.value
  if (!w || r <= l)
    return null
  const mid = (t + b) / 2
  const ports = [-44, -22, 0, 22, 44].map(o => mid + o)
  const clients = CLIENTS.map((c, i) => {
    const x = Math.max(28, c.fx * l)
    const y = c.fy * h
    const py = ports[c.port]!
    return { ...c, id: `c${i}`, x, y, py, d: c.dir === 'h' ? hCurve(x, y, l, py) : c.dir === 'late' ? lateCurve(x, y, l, py) : vCurve(x, y, l, py) }
  })
  const providers = w - r >= 200
    ? PROVIDERS.map((p, i) => {
        const x = r + Math.min(170, (w - r) * 0.4)
        const y = mid + (i === 0 ? -1 : 1) * Math.min(170, h * 0.16)
        const py = mid + (i === 0 ? -14 : 14)
        return { ...p, id: `p${i}`, x, y, py, d: hCurve(r, py, x, y) }
      })
    : []
  return { w, h, l, r, clients, providers }
})
/** 光点：每条线各有一到两个，周期与相位错开，看起来像持续不断、节奏不一的请求 */
const DOTS = [
  { line: 'c0', dur: 3.6, begin: 0 },
  { line: 'c1', dur: 4.2, begin: -1.4 },
  { line: 'c2', dur: 3.9, begin: -2.6 },
  { line: 'c3', dur: 3.1, begin: -0.7 },
  { line: 'c4', dur: 4.6, begin: -3.1 },
  { line: 'c1', dur: 4.2, begin: -3.5 },
  { line: 'p0', dur: 2.6, begin: -0.5 },
  { line: 'p1', dur: 2.9, begin: -1.8 },
]
</script>

<template>
  <div ref="root" class="ls" aria-hidden="true">
    <template v-if="scene">
      <svg class="ls__svg" :viewBox="`0 0 ${scene.w} ${scene.h}`" :width="scene.w" :height="scene.h">
        <defs>
          <linearGradient id="ls-fade-in" gradientUnits="userSpaceOnUse" x1="0" y1="0" :x2="scene.l" y2="0">
            <stop offset="0" stop-color="var(--accent)" stop-opacity="0.18" />
            <stop offset="1" stop-color="var(--accent)" stop-opacity="0.6" />
          </linearGradient>
          <linearGradient id="ls-fade-out" gradientUnits="userSpaceOnUse" :x1="scene.r" y1="0" :x2="scene.w" y2="0">
            <stop offset="0" stop-color="var(--accent)" stop-opacity="0.6" />
            <stop offset="1" stop-color="var(--accent)" stop-opacity="0.18" />
          </linearGradient>
        </defs>
        <path v-for="c in scene.clients" :id="`ls-${c.id}`" :key="c.id" :d="c.d" class="ls__line" stroke="url(#ls-fade-in)" />
        <path v-for="p in scene.providers" :id="`ls-${p.id}`" :key="p.id" :d="p.d" class="ls__line" stroke="url(#ls-fade-out)" />
        <!-- 源点（客户端、平台）与卡片边缘的接入端口 -->
        <circle v-for="c in scene.clients" :key="`s${c.id}`" :cx="c.x" :cy="c.y" r="4" class="ls__port" />
        <circle v-for="p in scene.providers" :key="`s${p.id}`" :cx="p.x" :cy="p.y" r="4" class="ls__port" />
        <circle v-for="c in scene.clients" :key="`k${c.id}`" :cx="scene.l" :cy="c.py" r="3.5" class="ls__port" />
        <circle v-for="p in scene.providers" :key="`k${p.id}`" :cx="scene.r" :cy="p.py" r="3.5" class="ls__port" />
        <template v-for="(dot, i) in DOTS" :key="`d${i}`">
          <g v-if="dot.line.startsWith('c') || scene.providers.length" class="ls__dot">
            <circle r="3" />
            <animateMotion :dur="`${dot.dur}s`" :begin="`${dot.begin}s`" repeatCount="indefinite"><mpath :href="`#ls-${dot.line}`" /></animateMotion>
            <animate attributeName="opacity" values="0;1;1;0" keyTimes="0;0.1;0.85;1" :dur="`${dot.dur}s`" :begin="`${dot.begin}s`" repeatCount="indefinite" />
          </g>
        </template>
      </svg>

      <div v-for="c in scene.clients" :key="c.name" class="ls__node" :class="`is-${c.label}`" :style="{ left: `${c.x}px`, top: `${c.y}px` }">
        <SquareTerminal :size="14" class="ls__ic" /><b>{{ c.name }}</b><small class="mono">{{ c.proto }}</small>
      </div>
      <div v-for="p in scene.providers" :key="p.name" class="ls__node is-above" :style="{ left: `${p.x}px`, top: `${p.y}px` }">
        <ProviderMark :provider="p.provider" :size="15" bare :label="false" /><b>{{ p.name }}</b><small class="mono">{{ p.path }}</small>
      </div>
    </template>
  </div>
</template>

<style scoped>
.ls { position: absolute; inset: 0; z-index: 0; pointer-events: none; }
.ls__svg { position: absolute; left: 0; top: 0; overflow: visible; }
.ls__line { fill: none; stroke-width: 1.5; }
.ls__port { fill: var(--bg); stroke: var(--accent); stroke-width: 2; }
.ls__dot { opacity: 0; filter: drop-shadow(0 0 6px var(--accent)); }
.ls__dot circle { fill: var(--accent); }
/* 节点：不垫卡片，只有图标 + 名称 + 等宽协议名；放在源点上方或下方，左缘与源点对齐 */
.ls__node { position: absolute; display: flex; align-items: center; gap: 6px; white-space: nowrap; }
.ls__node.is-above { transform: translate(-6px, calc(-100% - 10px)); }
.ls__node.is-below { transform: translate(-6px, 10px); }
.ls__ic { color: var(--text-2); }
.ls__node b { font-size: var(--text-sm); font-weight: 600; color: var(--text); }
.ls__node small { font-size: var(--text-xs); color: var(--text-2); }
@media (prefers-reduced-motion: reduce) { .ls__dot { display: none; } }
@media (max-width: 1100px) { .ls { display: none; } }
</style>
