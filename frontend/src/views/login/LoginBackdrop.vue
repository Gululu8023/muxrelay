<script setup lang="ts">
/**
 * 登录类页面共用的背景（管理员登录、密钥用量查询的输入页），只负责「底」，内容由页面自己放：
 *  - 页面底仍是控制台的 --bg，只叠加强调色：不另起一套登录专用配色，深色模式自动适配；
 *  - 点阵（每 24px 一个点）比线网格更安静，径向遮罩只保留中部；
 *  - 两团强调色光晕缓慢漂移（周期 22～26 秒，幅度很小）：左侧一团托住标题，右侧一团托住登录卡片（网关）。
 * 路由场景（客户端 → 网关 → 上游）在 LoginScene，只有管理员登录页用。
 * 纯装饰（aria-hidden）；「减少动态效果」时光晕不动。
 */
</script>

<template>
  <div class="bd" aria-hidden="true">
    <div class="bd__dots" />
    <i class="bd__glow is-a" />
    <i class="bd__glow is-b" />
  </div>
</template>

<style scoped>
.bd { position: absolute; inset: 0; z-index: 0; overflow: hidden; pointer-events: none; background: var(--bg); }
.bd__dots {
  position: absolute; inset: 0;
  background-image: radial-gradient(color-mix(in srgb, var(--accent) 30%, transparent) 1px, transparent 1.5px);
  background-size: 24px 24px;
  mask-image: radial-gradient(ellipse 75% 65% at 50% 50%, #000 25%, transparent 90%);
  -webkit-mask-image: radial-gradient(ellipse 75% 65% at 50% 50%, #000 25%, transparent 90%);
}
.bd__glow { position: absolute; border-radius: 50%; filter: blur(70px); }
.bd__glow.is-a { width: 560px; height: 560px; left: 8%; top: 14%; background: color-mix(in srgb, var(--accent) 14%, transparent); animation: bd-drift-a 22s ease-in-out infinite alternate; }
.bd__glow.is-b { width: 640px; height: 640px; right: 12%; top: 22%; background: color-mix(in srgb, var(--accent) 18%, transparent); animation: bd-drift-b 26s ease-in-out infinite alternate; }
@keyframes bd-drift-a { to { transform: translate(70px, 50px) scale(1.06); } }
@keyframes bd-drift-b { to { transform: translate(-60px, 40px) scale(1.1); } }
@media (prefers-reduced-motion: reduce) {
  .bd__glow { animation: none; }
}
</style>
