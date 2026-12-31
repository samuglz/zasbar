// The docs pages are built from the files in docs/, which stay the only source.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const DOCS = 'https://github.com/samuglz/zasbar/tree/main/docs/';

export function toPage(markdown) {
  const [, title, body] = markdown.replace(/\r\n/g, '\n').match(/^# (.+)\n([\s\S]*)$/);
  // Relative links only work on GitHub.
  const linked = body.replace(/\]\((?!#|https?:|images\/)([^)\s]+)\)/g, (_, path) => `](${new URL(path, DOCS)})`);
  return `---\ntitle: ${title}\n---\n${linked}`;
}

// One page per section of the guide. The index keeps the introduction and the first section.
export function splitGuide(markdown) {
  const [intro, first, ...rest] = markdown.replace(/\r\n/g, '\n').split(/^## /m);
  const index = toPage(`${intro.replace(/^# .+/, '# Getting started')}## ${first}`);
  const pages = rest.map((section) => {
    const title = section.slice(0, section.indexOf('\n'));
    const name = title.toLowerCase().replace(/[^a-z0-9]+/g, '-');
    return [`${name}.md`, toPage(`# ${section}`)];
  });
  // The pages live one folder below the images.
  return [['index.md', index], ...pages].map(([name, page]) => [name, page.replaceAll('](images/', '](../images/')]);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const read = (name) => readFileSync(new URL(`../../docs/${name}`, import.meta.url), 'utf8');
  const pages = new URL('../src/content/docs/docs/', import.meta.url);
  // Everything in it is generated, so a renamed section leaves no page behind.
  rmSync(pages, { recursive: true, force: true });
  mkdirSync(new URL('guide/', pages), { recursive: true });
  cpSync(new URL('../../docs/images/', import.meta.url), new URL('images/', pages), { recursive: true });
  writeFileSync(new URL('extensions.md', pages), toPage(read('extensions.md')));
  for (const [name, page] of splitGuide(read('guide.md'))) writeFileSync(new URL(`guide/${name}`, pages), page);
}
