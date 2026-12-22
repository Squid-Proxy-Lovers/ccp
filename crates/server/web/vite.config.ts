// SPDX-License-Identifier: AGPL-3.0-or-later
import {defineConfig, type Plugin} from 'vite';
import {readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {gzipSync} from 'node:zlib';
import {svelte} from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import basicSsl from '@vitejs/plugin-basic-ssl';

// Cargo embeds the source build from OUT_DIR/panel (or an explicit prebuild),
// so file names must be stable
// and the bundle must satisfy its CSP: no inline scripts, styles or hosts.
const upstream = process.env.CCP_PANEL_UPSTREAM ?? 'https://127.0.0.1:8443';
// The dev server runs on plain http://localhost by default: browsers treat localhost as
// a secure context, so there is no certificate to accept. Set CCP_PANEL_DEV_HTTPS=1 for a
// throwaway certificate instead (needed where a browser refuses Secure cookies over http).
const https = process.env.CCP_PANEL_DEV_HTTPS === '1';

// The Rust server also serves the panel shell at /join, outside Vite's base.
const joinPage: Plugin = {
  name: 'ccp-join-page',
  configureServer(server) {
    server.middlewares.use((request, _response, next) => {
      if (request.method === 'GET' && request.url === '/join') request.url = '/admin/';
      next();
    });
  },
};

// Paper 0.0.82 always inserts a style element, which the embedded panel's
// CSP rejects. StageShader supplies the canvas rules in the bundled stylesheet.
const externalShaderStyles: Plugin = {
  name: 'ccp-external-shader-styles',
  apply: 'build',
  transform(source, id) {
    if (!id.endsWith('/@paper-design/shaders/dist/shader-mount.js')) return;
    const guard = 'if (!this.ownerDocument.querySelector("style[data-paper-shader]"))';
    if (!source.includes(guard)) this.error('Review Paper shader styles for compatibility with the panel CSP.');
    return source.replace(guard, 'if (false)');
  },
};

// The panel embeds one JavaScript file. Keep Marked's notice with the code
// after minification so it doesn't require a separate static asset route.
const markdownNotice: Plugin = {
  name: 'ccp-markdown-notice',
  apply: 'build',
  generateBundle(_, bundle) {
    const script = bundle['app.js'];
    if (script?.type !== 'chunk') this.error('Missing panel script for Markdown notice.');
    const notice = readFileSync(new URL('./node_modules/marked/LICENSE', import.meta.url), 'utf8');
    script.code += `\n/*!\n${notice.replaceAll('*/', '* /')}\n*/\n`;
  },
};

// Read the final files so gzip includes the license notice and any output transforms.
const panelGzip: Plugin = {
  name: 'ccp-panel-gzip',
  apply: 'build',
  writeBundle({dir}) {
    if (!dir) this.error('Missing panel output directory.');
    for (const name of ['app.js', 'app.css']) {
      const file = join(dir, name);
      writeFileSync(`${file}.gz`, gzipSync(readFileSync(file), {level: 9}));
    }
  },
};

export default defineConfig({
  base: '/admin/',
  plugins: [tailwindcss(), svelte(), joinPage, externalShaderStyles, markdownNotice, panelGzip, https && basicSsl()],
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    cssCodeSplit: false,
    modulePreload: {polyfill: false},
    assetsInlineLimit: 0,
    reportCompressedSize: false,
    rollupOptions: {
      output: {
        codeSplitting: false,
        entryFileNames: 'app.js',
        chunkFileNames: 'app-[name].js',
        assetFileNames: asset => {
          const name = asset.names?.[0] ?? '';
          if (name.endsWith('.css')) return 'app.css';
          if (name.endsWith('.woff2')) return 'fonts/[name][extname]';
          return '[name][extname]';
        },
      },
    },
  },
  server: {
    proxy: {
      '/api': {
        target: upstream,
        secure: false,
        changeOrigin: true,
        configure: proxy => {
          // The server binds CSRF proof to its own origin.
          proxy.on('proxyReq', request => request.setHeader('origin', upstream));
        },
      },
    },
  },
});
