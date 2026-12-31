import assert from 'node:assert/strict';
import { test } from 'node:test';
import { splitGuide, toPage } from './sync-docs.mjs';

test('title goes to frontmatter and links that leave the file go to GitHub', () => {
  const page = toPage('# Writing Zasbar extensions\r\n\r\nSee [GitHub](../examples/extensions/github) and [Secrets](#secrets) and [store](https://a.com).\r\n');
  assert.ok(page.startsWith('---\ntitle: Writing Zasbar extensions\n---\n'));
  assert.ok(!page.includes('# Writing'));
  assert.ok(page.includes('](https://github.com/samuglz/zasbar/tree/main/examples/extensions/github)'));
  assert.ok(page.includes('](#secrets)'));
  assert.ok(page.includes('](https://a.com)'));
});

test('the guide gets a page per section, with the first one on the index', () => {
  const pages = splitGuide('# User guide\n\nIntro.\n\n## Global shortcuts\n\nKeys.\n\n## To-do list\n\n### Tasks\n\nWrite.\n');
  assert.deepEqual(pages.map(([name]) => name), ['index.md', 'to-do-list.md']);
  assert.ok(pages[0][1].includes('title: Getting started') && pages[0][1].includes('## Global shortcuts'));
  assert.ok(pages[1][1].startsWith('---\ntitle: To-do list\n---\n') && pages[1][1].includes('### Tasks'));
});
