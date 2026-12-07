import { createPinia } from 'pinia'

// 会话只保存在内存，浏览器 Cookie 才是认证依据。
export const pinia = createPinia()
