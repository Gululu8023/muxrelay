import MarkdownIt from 'markdown-it'

// Release 正文来自远端，只启用 Markdown，不允许原始 HTML、图片或可执行链接。
const markdown = new MarkdownIt({ html: false, linkify: false }).disable('image')
markdown.validateLink = value => {
  try { return ['https:', 'http:', 'mailto:'].includes(new URL(value, window.location.origin).protocol) }
  catch { return false }
}
markdown.renderer.rules.link_open = (tokens, index, options, _env, renderer) => {
  tokens[index]!.attrSet('target', '_blank')
  tokens[index]!.attrSet('rel', 'noopener noreferrer')
  return renderer.renderToken(tokens, index, options)
}
export const renderReleaseNotes = (source: string) => markdown.render(source)
