// Drives the PC Clean window through WebView2's debug port (testing only; start it with launch.ps1).
// Usage: node cdp.mjs <screenshot dir> <step> [step...]
// Steps: wait:<ms>  eval:<js>  waitfor:<js condition>  scheme:<light|dark>  shot:<name>
import { writeFileSync, mkdirSync } from 'node:fs';

const [outDir, ...steps] = process.argv.slice(2);
mkdirSync(outDir, { recursive: true });
const list = await (await fetch('http://127.0.0.1:9222/json/list')).json();
const page = list.find((t) => t.type === 'page');
if (!page) throw new Error('no page target');
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener('open', r, { once: true }));
let id = 0;
const pending = new Map();
const logs = [];
ws.addEventListener('message', (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); }
  if (msg.method === 'Runtime.consoleAPICalled') logs.push(`${msg.params.type}: ${msg.params.args.map((a) => a.value ?? a.description).join(' ')}`);
  if (msg.method === 'Runtime.exceptionThrown') logs.push(`UNCAUGHT: ${msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text}`);
});
const send = (method, params = {}) => new Promise((res) => {
  const i = ++id; pending.set(i, res); ws.send(JSON.stringify({ id: i, method, params }));
});
const evaluate = async (expr) => {
  const r = await send('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.result?.exceptionDetails) return `EXCEPTION: ${r.result.exceptionDetails.exception?.description || r.result.exceptionDetails.text}`;
  return r.result?.result?.value;
};
await send('Runtime.enable');
for (const s of steps) {
  const [kind, ...rest] = s.split(':');
  const arg = rest.join(':');
  if (kind === 'wait') await new Promise((r) => setTimeout(r, Number(arg)));
  else if (kind === 'eval') console.log('eval>', JSON.stringify(await evaluate(arg)));
  else if (kind === 'waitfor') {
    const t0 = Date.now();
    while (!(await evaluate(arg))) {
      if (Date.now() - t0 > 120000) { console.log('TIMEOUT waiting for', arg); break; }
      await new Promise((r) => setTimeout(r, 250));
    }
  } else if (kind === 'scheme') {
    await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: arg }] });
  } else if (kind === 'shot') {
    const r = await send('Page.captureScreenshot', { format: 'png' });
    writeFileSync(`${outDir}/${arg}.png`, Buffer.from(r.result.data, 'base64'));
    console.log('shot>', arg);
  }
}
if (logs.length) console.log(`console:\n${logs.join('\n')}`);
ws.close();
