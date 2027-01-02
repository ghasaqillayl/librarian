import { readFile, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { build } from 'vite';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const outDir = path.join(root, 'node_modules', '.prerender');
const distIndex = path.join(root, 'dist', 'index.html');

await build({
  root,
  logLevel: 'warn',
  build: {
    ssr: 'src/entry-server.tsx',
    outDir,
    emptyOutDir: true,
    rollupOptions: {
      output: { entryFileNames: 'entry-server.js' },
    },
  },
});

const { renderLanding } = await import(pathToFileURL(path.join(outDir, 'entry-server.js')).href);
const markup = renderLanding();

const template = await readFile(distIndex, 'utf8');
if (!template.includes('<div id="root"></div>')) {
  throw new Error('dist/index.html is missing the <div id="root"></div> mount point');
}
const html = template.replace('<div id="root"></div>', `<div id="root">${markup}</div>`);
await writeFile(distIndex, html, 'utf8');

const words = markup
  .replace(/<[^>]+>/g, ' ')
  .split(/\s+/)
  .filter(Boolean).length;
console.log(`Prerendered landing page into dist/index.html (${words} words)`);
