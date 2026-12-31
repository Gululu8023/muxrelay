import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import ts from 'typescript'

export const dataModule = code => `data:text/javascript;base64,${Buffer.from(code).toString('base64')}`

export async function sourceModule(path, imports = {}) {
  const source = await readFile(new URL(`../src/${path}`, import.meta.url), 'utf8')
  return sourceUrl(source, imports)
}

export function sourceUrl(source, imports) {
  const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ESNext, module: ts.ModuleKind.ESNext } })
  return dataModule(outputText.replace(/from (['"])([^'"]+)\1/g, (statement, quote, name) => {
    assert.ok(imports[name], `Unexpected runtime dependency: ${name}`)
    return `from ${quote}${imports[name]}${quote}`
  }).replaceAll('import.meta.env', '({ DEV: false })'))
}
