/** A Cfx hash is an expression. Keep byte-independent JS offsets and every line intact.
 * Use an opaque identifier so the index never treats the hash as an editable number.
 * Malformed strings are left for the parser to reject.
 */
export function maskLuaHashes(source: string) {
  if (!source.includes('`')) return source
  const long = /\[(=*)\[/y
  const chunks: string[] = []
  let i = 0,
    start = 0
  while (i < source.length) {
    const c = source[i]
    if (c === '"' || c === "'") {
      i++
      while (i < source.length) {
        if (source[i] === '\\') i += 2
        else if (source[i++] === c) break
      }
      continue
    }
    const comment = c === '-' && source[i + 1] === '-'
    if (comment) i += 2
    if (source[i] === '[') {
      long.lastIndex = i
      const m = long.exec(source)
      if (m) {
        const end = ']' + m[1] + ']'
        const to = source.indexOf(end, long.lastIndex)
        if (to === -1) break
        i = to + end.length
        continue
      }
    }
    if (comment) {
      while (i < source.length && source[i] !== '\n' && source[i] !== '\r') i++
    } else if (c === '`') {
      const to = source.indexOf('`', i + 1)
      if (to === -1 || /[\r\n]/.test(source.slice(i + 1, to))) break
      chunks.push(source.slice(start, i), ' _'.padEnd(to - i + 1, ' '))
      start = i = to + 1
    } else i++
  }
  return chunks.join('') + source.slice(start)
}
