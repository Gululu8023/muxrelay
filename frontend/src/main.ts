import { createApp } from 'vue'
import App from './App.vue'
import { router } from './router'
import { useTheme } from './theme/useTheme'
import './styles/index.css'
import { installOverlayScroll } from './ui/overlayScroll'
import { pinia } from './stores'
import { i18n } from './i18n'
import { authPlugin } from './plugins/auth'

useTheme()
installOverlayScroll()
createApp(App).use(pinia).use(i18n).use(authPlugin).use(router).mount('#app')
