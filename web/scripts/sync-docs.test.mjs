import assert from 'node:assert/strict';
import { test } from 'node:test';
import { toPage } from './sync-docs.mjs';

test('title goes to frontmatter and links that leave the file go to GitHub', () => {
  const page = toPage('# Writing Zasbar extensions\r\n\r\nSee [GitHub](../examples/extensions/github) and [Secrets](#secrets) and [store](https://a.com).\r\n');
  assert.ok(page.startsWith('---\ntitle: Writing Zasbar extensions\n---\n'));
  assert.ok(!page.includes('# Writing'));
  assert.ok(page.includes('](https://github.com/samuglz/zasbar/tree/main/examples/extensions/github)'));
  assert.ok(page.includes('](#secrets)'));
  assert.ok(page.includes('](https://a.com)'));
});
