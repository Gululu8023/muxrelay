import assert from 'node:assert/strict'
import { readFile, readdir } from 'node:fs/promises'
import test from 'node:test'
import { dataModule, sourceModule } from './sourceModule.mjs'

test('drawing previews use only server documents matching the original result', async () => {
  const { artworkOf } = await import(await sourceModule('views/quality/drawing.ts'))
  const run = { module: 'drawing', status: 'completed', verdict: 'unknown', completed: 1, total: 1 }
  for (const format of ['html', 'svg']) {
    const content = `<${format}></${format}>`
    const item = { status: 'invalid_' + format, answer: 'raw text', finish: 'Stop', revalidatedArtwork: { format, content } }
    assert.equal(artworkOf(run, item).content, content)
    assert.equal(artworkOf(run, item).revalidated, true)
    assert.equal(artworkOf(run, { ...item, revalidatedArtwork: undefined, artwork: content, artworkFormat: format }), undefined)
    for (const status of ['truncated', 'wrong_format', 'invalid_artwork', 'running', 'failed', format === 'html' ? 'invalid_svg' : 'invalid_html'])
      assert.equal(artworkOf(run, { ...item, status }), undefined)
    for (const finish of ['Length', null]) assert.equal(artworkOf(run, { ...item, finish }), undefined)
    for (const status of ['running', 'cancelled', 'failed', 'interrupted']) assert.equal(artworkOf({ ...run, status }, item), undefined)
    const drawn = { ...run, verdict: 'drawn' }
    assert.equal(artworkOf(drawn, item), undefined)
    const current = artworkOf(drawn, { ...item, status: 'completed', artworkFormat: format, artwork: 'original' })
    assert.equal(current.content, 'original')
    assert.equal(current.revalidated, false)
  }
})

test('quality copy on HTTP writes plain text during the click and reports success or failure', async () => {
  const toast = dataModule('export const messages = []; export const useToast = () => ({ push: (...args) => messages.push(args) })')
  const { messages } = await import(toast)
  const { useCopy } = await import(await sourceModule('views/quality/useCopy.ts', {
    '@/composables/useToast': toast, '@/i18n': dataModule('export const t = key => key'),
    '@/utils/clipboard': await sourceModule('utils/clipboard.ts'),
  }))
  const { copy, copyRequest } = useCopy()
  const original = ['navigator', 'document'].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)])
  let listener, written
  try {
    Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {} })
    globalThis.document = {
      addEventListener(type, handler) { listener = handler },
      removeEventListener() { listener = undefined },
      execCommand() {
        listener({ preventDefault() {}, stopImmediatePropagation() {}, clipboardData: { setData(type, text) { written = [type, text] } } })
        return true
      },
    }
    for (const done of ['quality.sourceCopied', 'quality.promptCopied', 'quality.digestCopied']) {
      const pending = copy(done, done)
      assert.deepEqual(written, ['text/plain', done])
      assert.equal(listener, undefined)
      await pending
      assert.deepEqual(messages.pop(), [done, 'success'])
    }
    const request = { model: 'example' }
    await copyRequest({ item: { request } })
    assert.deepEqual(written, ['text/plain', JSON.stringify(request, null, 2)])
    assert.deepEqual(messages.pop(), ['quality.requestCopied', 'success'])
    document.execCommand = () => false
    await copy('answer', 'quality.sourceCopied')
    assert.deepEqual(messages.pop(), ['quality.copyFailed', 'danger'])
  } finally {
    for (const [key, descriptor] of original) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor)
      else delete globalThis[key]
    }
  }
})

test('console components cannot bypass the HTTP-compatible clipboard utility', async () => {
  const root = new URL('../src/', import.meta.url)
  for (const file of await readdir(root, { recursive: true })) {
    const path = file.replaceAll('\\', '/')
    if (path === 'utils/clipboard.ts' || !/\.(?:vue|[jt]s)$/.test(path)) continue
    const source = await readFile(new URL(path, root), 'utf8')
    assert.doesNotMatch(source, /\bnavigator\s*\??\.\s*clipboard\b|\.writeText\s*\(|\bexecCommand\s*\(\s*['"]copy['"]/, path)
  }
})
