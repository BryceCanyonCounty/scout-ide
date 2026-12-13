/**
 * Files the page links to: relative paths such as `style.css`, absolute paths such as `/app.js`,
 * and game-only addresses (`nui://...`, `https://cfx-nui-<resource>/...`). Web addresses are left out.
 */
export function findLinkedFiles(html: string): string[] {
  const found = new Set<string>();
  // Template contents stay inert. Never mount these nodes or load their URLs.
  const template = document.createElement('template');
  template.innerHTML = html;
  const tags = template.content.querySelectorAll('script, img, link, source, video, audio, iframe, embed');
  for (const tag of Array.from(tags)) {
    const url = tag.getAttribute(tag.localName === 'link' ? 'href' : 'src')?.trim();
    if (!url || url.startsWith('#')) continue;
    if (/['"+${}<>\s]/.test(url)) continue;
    if (/^(?:data|blob|about|javascript|mailto):/i.test(url)) continue;
    if (/^(?:https?:)?\/\//i.test(url) && !/^(?:https?:)?\/\/cfx-nui-/i.test(url)) continue;
    found.add(url);
  }
  return Array.from(found);
}
