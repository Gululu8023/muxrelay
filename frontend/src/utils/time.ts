import { shallowRef } from 'vue'

// 管理员和 Key 共用服务端会话提供的部署时区；加载前保持未知，不能回退到浏览器时区。
export const deploymentTimeZone = shallowRef<string | null>(null)

export function deploymentDateTime(value: string | number): string | null {
  if (!deploymentTimeZone.value) return null
  const parts = Object.fromEntries(new Intl.DateTimeFormat('en-CA', {
    timeZone: deploymentTimeZone.value,
    year: 'numeric', month: '2-digit', day: '2-digit',
    hour: '2-digit', minute: '2-digit', second: '2-digit', hourCycle: 'h23',
  }).formatToParts(new Date(value)).map(part => [part.type, part.value]))
  return `${parts.year}-${parts.month}-${parts.day} ${parts.hour}:${parts.minute}:${parts.second}`
}

export function deploymentDateInput(value: number): string {
  return deploymentDateTime(value)?.slice(0, 16).replace(' ', 'T') ?? ''
}
