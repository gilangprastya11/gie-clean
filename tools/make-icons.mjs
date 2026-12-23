// Draws the app icons from app/icons/*.svg, using Chrome to render them.
// Usage: node tools/make-icons.mjs [path to chrome.exe]
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const chrome = process.argv[2] || 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const icons = new URL('../app/icons/', import.meta.url);
const profile = mkdtempSync(join(tmpdir(), 'pc-clean-icons-'));
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

const browser = spawn(chrome, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { stdio: 'ignore' });
const portFile = join(profile, 'DevToolsActivePort');
for (let i = 0; i < 60 && !existsSync(portFile); i++) await wait(250);
await wait(300);
const port = readFileSync(portFile, 'utf8').split('\n')[0];
const page = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === 'page');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r, { once: true }));
let id = 0;
const send = (method, params) => new Promise((done) => {
  const mine = ++id;
  const on = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id === mine) { ws.removeEventListener('message', on); done(msg.result); }
  };
  ws.addEventListener('message', on);
  ws.send(JSON.stringify({ id: mine, method, params }));
});

async function render(size) {
  const svg = readFileSync(new URL(size <= 32 ? 'icon-small.svg' : 'icon.svg', icons), 'utf8')
    .replace('<svg ', `<svg width="${size}" height="${size}" `);
  const r = await send('Runtime.evaluate', { awaitPromise: true, returnByValue: true, expression: `(async () => {
    const img = new Image();
    img.src = 'data:image/svg+xml;base64,${Buffer.from(svg).toString('base64')}';
    await img.decode();
    const c = document.createElement('canvas'); c.width = c.height = ${size};
    c.getContext('2d').drawImage(img, 0, 0);
    return c.toDataURL('image/png').split(',')[1];
  })()` });
  if (!r.result?.value) throw new Error(`could not draw the ${size} px icon`);
  return Buffer.from(r.result.value, 'base64');
}

const sizes = [16, 24, 32, 48, 64, 128, 256];
const pngs = [];
for (const s of sizes) pngs.push(await render(s));
const big = await render(512);
await Promise.race([send('Browser.close', {}), wait(2000)]);
browser.kill();

// An .ico file is a small table of contents followed by the PNGs.
const head = Buffer.alloc(6 + 16 * sizes.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(sizes.length, 4);
let at = head.length;
pngs.forEach((p, i) => {
  const o = 6 + 16 * i;
  head[o] = head[o + 1] = sizes[i] % 256;
  head.writeUInt16LE(1, o + 4);
  head.writeUInt16LE(32, o + 6);
  head.writeUInt32LE(p.length, o + 8);
  head.writeUInt32LE(at, o + 12);
  at += p.length;
});
writeFileSync(new URL('icon.ico', icons), Buffer.concat([head, ...pngs]));
writeFileSync(new URL('icon.png', icons), big);
writeFileSync(new URL('../app/ui/icon.png', import.meta.url), pngs[5]);
await wait(1000);
try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch { /* Windows clears Temp later */ }
console.log('icons written');
process.exit(0);
