import { fileURLToPath, URL } from 'node:url'
import { readFileSync } from 'node:fs'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'

// 登录前也显示本次构建的版本，不依赖管理员接口或原型里的演示版本。
const version = process.env.MUXRELAY_VERSION || /^version:\s*(\S+)/m.exec(readFileSync(new URL('../release/version.yaml', import.meta.url), 'utf8'))?.[1]
if (!version) throw new Error('Missing MuxRelay build version')

export default defineConfig({
  define: { __MUXRELAY_VERSION__: JSON.stringify(version) },
  plugins: [vue()],
  // 语言包和更新说明渲染库独立缓存，页面组件继续按路由懒加载。
  build: {
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [
            { name: 'messages', test: /[\\/]src[\\/]i18n[\\/].+\.json$/ },
            { name: 'markdown', test: /[\\/]node_modules[\\/]markdown-it[\\/]/ },
          ],
        },
      },
    },
  },
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  server: {
    port: 5173,
    strictPort: true,
    proxy: {
      '/dev': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true,
        rewrite: path => path.replace(/^\/dev/, ''),
        cookiePathRewrite: { '/api/auth': '/dev/api/auth' },
      },
    },
  },
})
