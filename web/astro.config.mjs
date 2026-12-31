// @ts-check
import starlight from '@astrojs/starlight';
import { defineConfig } from 'astro/config';

export default defineConfig({
  site: 'https://samuglz.github.io',
  base: '/zasbar',
  integrations: [
    starlight({
      title: 'Zasbar',
      logo: { src: './public/icon.png', alt: '' },
      favicon: '/icon.png',
      customCss: ['./src/styles/theme.css'],
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/samuglz/zasbar' }],
      sidebar: [{ label: 'Extensions API', slug: 'docs/extensions' }],
    }),
  ],
});
