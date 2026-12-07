export type ProxyProtocol = 'http' | 'https' | 'socks5' | 'socks5h'
export const protocols: { label: string, value: ProxyProtocol }[] = [
  { label: 'HTTP', value: 'http' }, { label: 'HTTPS', value: 'https' },
  { label: 'SOCKS5', value: 'socks5' }, { label: 'SOCKS5H', value: 'socks5h' },
]

/** 解析失败只返回分类，不将可能带凭据的输入写进错误。 */
export function parseConnection(value: string, protocol: ProxyProtocol = 'http'): URL | null {
  if (value.length > 4096 || /[\u0000-\u001f\u007f]/.test(value)) return null
  let input = value.trim()
  if (!input.includes('://')) {
    const match = /^(\[[^\]]+\]|[^:\s]+):(\d+)(?::([^:]*):(.*))?$/.exec(input)
    if (!match) return null
    const [, host, port, username, password] = match
    input = protocol + '://' + (username !== undefined ? encodeURIComponent(username) + ':' + encodeURIComponent(password!) + '@' : '') + host + ':' + port
  }
  try {
    const url = new URL(input)
    const port = url.port ? Number(url.port) : url.protocol === 'http:' ? 80 : url.protocol === 'https:' ? 443 : 0
    if (!protocols.some(p => p.value + ':' === url.protocol) || !url.hostname || port < 1 || port > 65535 || !['', '/'].includes(url.pathname) || url.search || url.hash) return null
    return url
  }
  catch { return null }
}
export function connectionFields(endpoint: string) {
  const url = new URL(endpoint)
  return {
    protocol: url.protocol.slice(0, -1) as ProxyProtocol,
    host: url.hostname,
    port: url.port || (url.protocol === 'http:' ? '80' : url.protocol === 'https:' ? '443' : ''),
  }
}
