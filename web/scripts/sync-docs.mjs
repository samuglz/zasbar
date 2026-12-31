// The docs page is built from docs/extensions.md, which stays the only source.
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const DOCS = 'https://github.com/samuglz/zasbar/tree/main/docs/';

export function toPage(markdown) {
  const [, title, body] = markdown.replace(/\r\n/g, '\n').match(/^# (.+)\n([\s\S]*)$/);
  // Relative links only work on GitHub.
  const linked = body.replace(/\]\((?!#|https?:)([^)\s]+)\)/g, (_, path) => `](${new URL(path, DOCS)})`);
  return `---\ntitle: ${title}\n---\n${linked}`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const source = new URL('../../docs/extensions.md', import.meta.url);
  writeFileSync(new URL('../src/content/docs/docs/extensions.md', import.meta.url), toPage(readFileSync(source, 'utf8')));
}
