// Shows the window's page in a normal browser with made-up results. Nothing is scanned or deleted.
// Usage: node tools/gui-test/preview.mjs, then open http://127.0.0.1:8765 (add ?empty for the first run).
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';

const ui = new URL('../../app/ui/', import.meta.url);
const types = { html: 'text/html', js: 'text/javascript', css: 'text/css', png: 'image/png', ttf: 'font/ttf' };
const files = ['index.html', 'style.css', 'art.js', 'app.js', 'icon.png', 'fonts/Gabarito.ttf'];
createServer((req, res) => {
  const name = new URL(req.url, 'http://x').pathname.slice(1) || 'index.html';
  let body;
  if (name === 'preview-data.js') body = readFileSync(new URL('preview-data.js', import.meta.url));
  else if (files.includes(name)) body = readFileSync(new URL(name, ui));
  else { res.writeHead(404).end(); return; }
  if (name === 'index.html') body = String(body).replace('<script', '<script src="preview-data.js"></script>\n<script');
  res.writeHead(200, {
    'content-type': types[name.split('.').pop()], 'cache-control': 'no-store',
    'content-security-policy': "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:",
  }).end(body);
}).listen(8765, '127.0.0.1', () => console.log('http://127.0.0.1:8765'));
