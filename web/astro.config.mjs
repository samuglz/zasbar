// @ts-check
import starlight from '@astrojs/starlight';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://samuglz.github.io',
  base: '/zasbar',
  vite: { plugins: [tailwindcss()] },
  integrations: [
    starlight({
      title: 'Zasbar',
      logo: { src: './public/icon.png', alt: '' },
      favicon: '/icon.png',
      customCss: ['./src/styles/global.css', './src/styles/theme.css'],
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/samuglz/zasbar' }],
      sidebar: [
        { label: 'Start here', items: ['docs/guide', 'docs/guide/launcher', 'docs/guide/appearance-language-and-startup', 'docs/guide/updates'] },
        {
          label: 'Tools',
          items: ['docs/guide/calculator', 'docs/guide/window-management', 'docs/guide/clipboard-history', 'docs/guide/emojis-and-symbols', 'docs/guide/to-do-list', 'docs/guide/magnifier', 'docs/guide/colors', 'docs/guide/system-actions', 'docs/guide/files', 'docs/guide/claude-code'],
        },
        { label: 'Extensions', items: ['docs/guide/extensions', { label: 'Extensions API', slug: 'docs/extensions' }] },
      ],
    }),
  ],
});
