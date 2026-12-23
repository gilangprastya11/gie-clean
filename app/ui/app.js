// PC Clean desktop window. Shows results and asks; the Rust side does all checking and deleting.
'use strict';

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, fn) => window.__TAURI__.event.listen(ev, fn);

const MAX_SCAN_AGE_MS = 24 * 60 * 60 * 1000;

const S = {
  report: null,          // last ScanReport
  selected: new Set(),   // picked item numbers
  results: new Map(),    // number -> {status, text} after cleaning
  busy: '',             // what is running: 'scan', 'check', 'clean', 'update' or ''
  happy: false,         // just cleaned something
  view: 'results',
  plan: null,
};

// ---------- helpers ----------

const $ = (id) => document.getElementById(id);

function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => (
    { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

function size(bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let v = bytes, i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  if (i === 0) return `${bytes} B`;
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

function age(days) {
  if (days === null || days === undefined) return 'empty';
  if (days === 0) return 'changed today';
  if (days === 1) return 'changed yesterday';
  return `changed ${days} days ago`;
}

function ago(ms) {
  const min = Math.round((Date.now() - ms) / 60000);
  if (min < 1) return 'just now';
  if (min < 60) return `${min} min ago`;
  const h = Math.round(min / 60);
  if (h < 24) return `${h} h ago`;
  return `${Math.round(h / 24)} days ago`;
}

function clock(ms) {
  return new Date(ms).toLocaleString(undefined, { weekday: 'short', hour: '2-digit', minute: '2-digit' });
}

const LABELS = {
  used_installer: 'Installer', steam_leftover: 'Steam leftover', steam_backup: 'Steam backup',
  app_leftover: 'App leftover', nvidia_installer: 'NVIDIA installer', temp_files: 'Temp files',
  crash_dumps: 'Crash dumps', cache: 'Cache', large_folder: 'Large folder',
};

function baseName(p) {
  const parts = String(p).split(/[\\/]+/).filter(Boolean);
  return parts[parts.length - 1] || p;
}

function title(f) {
  const name = baseName(f.path);
  if (f.category === 'crash_dumps') {
    const parts = String(f.path).split(/[\\/]+/).filter(Boolean);
    return `${parts[parts.length - 2] || ''} crash dumps`.trim();
  }
  if (f.category === 'temp_files') return `Temp files (${name})`;
  if (f.category === 'nvidia_installer') return `NVIDIA installer files (${name})`;
  return name;
}

const icon = (id, cls = 'ic') => `<svg class="${cls}" aria-hidden="true"><use href="#${id}"/></svg>`;

function scanIsOld() {
  return !S.report || !S.report.scanned_at_ms || Date.now() - S.report.scanned_at_ms > MAX_SCAN_AGE_MS;
}

// ---------- banner and progress ----------

function showBanner(kind, html) {
  const b = $('banner');
  b.className = `banner ${kind}`;
  b.innerHTML = `${icon({ error: 'i-x', ok: 'i-check' }[kind] || 'i-alert')}<div>${html}</div>
    <button type="button" class="icon-btn banner-close" aria-label="Close message">${icon('i-x')}</button>`;
  b.hidden = false;
  b.querySelector('.banner-close').onclick = () => { b.hidden = true; };
}
function hideBanner() { $('banner').hidden = true; }

function setBusy(kind, titleText) {
  S.busy = kind;
  if (kind) {
    S.busyTitle = titleText;
    $('progress-title').textContent = titleText;
    $('progress-detail').textContent = '';
  }
  for (const id of ['btn-quick', 'btn-full', 'btn-update']) $(id).disabled = !!kind;
  placeProgress();
  updateHero();
  updateBar();
  for (const el of document.querySelectorAll('#view-results input[type="checkbox"]')) {
    el.disabled = !!kind || el.dataset.locked === '1';
  }
}

// The hero shows progress when it is on screen; otherwise a floating pill does.
function heroShowsProgress() {
  return S.busy !== 'update' && S.view === 'results' && $('content').scrollTop < 120;
}
function placeProgress() { $('progress').hidden = !S.busy || heroShowsProgress(); }

// ---------- hero scene ----------

const remaining = () => (S.report ? S.report.findings.filter((f) => f.risk !== 'info_only' && !S.results.has(f.number)) : []);
const total = (xs) => xs.reduce((a, f) => a + f.bytes, 0);
const count = (n) => `${n} ${n === 1 ? 'item' : 'items'}`;

function heroHtml() {
  return `<section class="hero" id="hero">
    ${SKYLINE}<div class="belt" aria-hidden="true"></div><div class="on-belt" id="on-belt" aria-hidden="true"></div>
    <div class="hero-text"><h2 class="hero-title" id="hero-title"></h2><p class="hero-sub" id="hero-sub"></p>
      <div class="hero-actions" id="hero-actions" hidden>
        <button type="button" class="btn btn-primary" data-scan="full">${icon('i-refresh')}Full scan</button>
        <button type="button" class="btn btn-secondary" data-scan="quick">${icon('i-zap')}Quick scan</button></div></div>
    <div id="hero-raccoon"></div>
  </section>`;
}

// Shows what is going on: the raccoon's mood, the words, and what lies on the belt.
function updateHero() {
  const hero = $('hero');
  if (!hero) return;
  const left = remaining();
  const working = S.busy && S.busy !== 'update';
  const mood = S.busy === 'clean' ? 'toss' : working ? 'scan' : S.happy ? 'happy' : S.report && !left.length ? 'sleep' : 'idle';
  if (hero.dataset.mood !== mood) {
    hero.dataset.mood = mood;
    $('hero-raccoon').innerHTML = raccoon(mood);
  }
  hero.classList.toggle('busy', !!working);

  const bytes = total(left);
  let head, sub;
  if (working) {
    head = S.busyTitle;
    sub = 'Starting';
  } else if (!S.report) {
    head = 'See what is really using your space';
    sub = 'Finds old installers, leftovers from removed apps and games, and temp files. Scanning only reads, it never deletes.';
  } else if (left.length) {
    head = `${size(bytes)} to clean`;
    sub = `${count(left.length)} found. Nothing goes until you confirm.`;
  } else if (S.results.size) {
    head = 'All clean';
    sub = 'Everything from this scan is dealt with.';
  } else {
    head = 'Nothing to clean';
    sub = 'No forgotten installers, leftovers or temp files worth removing.';
  }
  $('hero-title').textContent = head;
  $('hero-title').classList.toggle('long', head.length > 20);
  $('hero-sub').textContent = sub;
  $('hero-sub').classList.remove('path');
  $('hero-actions').hidden = !!S.report || !!working;

  // At rest the belt holds one sticker for each kind of thing found.
  const kinds = [...new Set(left.map((f) => f.category))].slice(0, 5);
  $('on-belt').innerHTML = working || !S.report ? '' : kinds.map((k) => sticker(k)).join('');
  runBelt(working ? kinds : null);
}

const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

let beltTimer = 0;
// While working, stickers ride the belt and hop into the bin.
function runBelt(kinds) {
  clearInterval(beltTimer);
  beltTimer = 0;
  for (const r of document.querySelectorAll('.rider')) r.remove();
  if (!kinds || calm()) return;
  const deck = kinds.length ? kinds : ['used_installer', 'temp_files', 'steam_leftover', 'app_leftover', 'nvidia_installer', 'crash_dumps'];
  let n = 0;
  const send = () => {
    const hero = $('hero');
    if (!hero || document.hidden) return;
    const el = document.createElement('div');
    el.className = 'rider';
    el.innerHTML = sticker(deck[n++ % deck.length]);
    hero.insertBefore(el, $('hero-raccoon'));
    const end = hero.clientWidth - 200;
    const at = (x, y, r, s) => `translate(${x}px, ${y}px) rotate(${r}deg) scale(${s})`;
    el.animate([
      { transform: at(-60, 0, 0, 1), offset: 0 },
      { transform: at(end - 40, 0, 0, 1), offset: 0.72, easing: 'cubic-bezier(.2,.7,.5,1)' },
      { transform: at(end + 15, -105, 40, 1), offset: 0.87, easing: 'cubic-bezier(.5,0,.9,.6)' },
      { transform: at(end + 58, -34, 100, 0.35), offset: 1 },
    ], { duration: 2400 }).finished.then(() => el.remove(), () => {});
  };
  send();
  beltTimer = setInterval(send, 620);
}

// Counts a size up or down to its new value.
function countTo(el, to) {
  const from = Number(el.dataset.bytes || 0);
  el.dataset.bytes = to;
  if (calm() || from === to) { el.textContent = size(to); return; }
  const t0 = performance.now();
  const step = (t) => {
    if (Number(el.dataset.bytes) !== to) return;
    const k = Math.min(1, (t - t0) / 700);
    el.textContent = size(Math.round(from + (to - from) * (1 - (1 - k) ** 3)));
    if (k < 1) requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
}

function bumpBag(delay) {
  $('bag').animate([{ transform: 'scale(1)' }, { transform: 'scale(1.28, .8)' }, { transform: 'scale(.88, 1.18)' }, { transform: 'scale(1)' }],
    { duration: 420, delay, easing: 'ease-out' });
}

// A ticked item's sticker flies along a dashed trail into the bag, or back out when unticked.
function fly(num, into, delay = 0) {
  const from = document.querySelector(`#it-${num}`)?.closest('.item')?.querySelector('.sticker');
  if (!from || calm() || $('actionbar').hidden) return;
  const area = $('content').getBoundingClientRect();
  const a = from.getBoundingClientRect(), b = $('bag').getBoundingClientRect();
  if (a.bottom < area.top || a.top > area.bottom) return; // scrolled out of sight
  const p = [a.x + a.width / 2, a.y + a.height / 2], q = [b.x + b.width / 2, b.y + b.height / 2];
  const bend = Math.min(280, 130 + Math.abs(q[1] - p[1]) / 2);
  const [s, e] = into ? [p, q] : [q, p];
  const d = `M${s[0]} ${s[1]}C${s[0] + bend} ${s[1] - 50} ${e[0] + bend} ${e[1] - 50} ${e[0]} ${e[1]}`;
  const time = { duration: 620, delay, easing: 'cubic-bezier(.45,.05,.5,1)', fill: 'both' };

  const sky = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  sky.setAttribute('class', 'sky');
  sky.innerHTML = `<defs><mask id="fly-${num}" maskUnits="userSpaceOnUse" x="0" y="0" width="${innerWidth}" height="${innerHeight}">
    <path d="${d}" fill="none" stroke="#fff" stroke-width="8" pathLength="1" stroke-dasharray="1 1"/></mask></defs>
    <path class="trail" d="${d}" mask="url(#fly-${num})"/>`;
  const el = document.createElement('div');
  el.className = 'flyer';
  el.innerHTML = from.outerHTML;
  el.style.offsetPath = `path("${d}")`;
  el.style.offsetRotate = '0deg';
  document.body.append(sky, el);
  sky.querySelector('mask path').animate([{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], time);
  sky.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 260, delay: delay + 600, fill: 'forwards' })
    .finished.then(() => { sky.remove(); el.remove(); }, () => {});
  el.animate([
    { offsetDistance: '0%', transform: `scale(${into ? 1 : 0.3})`, opacity: 1 },
    { offsetDistance: '50%', transform: 'scale(1.25) rotate(18deg)', opacity: 1, offset: 0.5 },
    { offsetDistance: '96%', transform: `scale(${into ? 0.4 : 1})`, opacity: 1, offset: 0.96 },
    { offsetDistance: '100%', transform: `scale(${into ? 0.3 : 1})`, opacity: 0 },
  ], time);
  bumpBag(into ? delay + 560 : delay);
}

function confetti(box) {
  if (calm()) return;
  const colors = ['#FFCB3D', '#F4622E', '#F894BF', '#4AA3F5', '#FFFFFF', '#7B5BE0'];
  const w = box.clientWidth, h = box.clientHeight;
  for (let i = 0; i < 44; i++) {
    const c = document.createElement('i');
    c.className = 'confetti';
    c.style.background = colors[i % colors.length];
    c.style.left = `${Math.random() * w}px`;
    c.style.top = '-18px';
    box.append(c);
    const spin = (Math.random() - 0.5) * 900, drift = (Math.random() - 0.5) * 90;
    c.animate([{ transform: 'none' }, { transform: `translate(${drift}px, ${h + 40}px) rotate(${spin}deg)` }],
      { duration: 1100 + Math.random() * 1100, delay: Math.random() * 500, easing: 'cubic-bezier(.3,.2,.7,1)', fill: 'both' })
      .finished.then(() => c.remove(), () => {});
  }
}

// ---------- views ----------

function setView(v) {
  S.view = v;
  $('nav').style.setProperty('--at', ['results', 'large', 'log'].indexOf(v));
  for (const b of document.querySelectorAll('.nav-item')) {
    if (b.dataset.view === v) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  }
  $('view-results').hidden = v !== 'results';
  $('view-large').hidden = v !== 'large';
  $('view-log').hidden = v !== 'log';
  $('view-title').textContent = { results: 'Scan results', large: 'Biggest folders', log: 'Deletion log' }[v];
  if (v === 'log') renderLog();
  if (v === 'large') growBars();
  placeProgress();
  updateBar();
}

function renderMeta() {
  const r = S.report;
  if (!r) { $('scan-meta').textContent = 'No scan yet. Scanning only reads; it changes nothing.'; return; }
  const when = r.scanned_at_ms ? `${clock(r.scanned_at_ms)} (${ago(r.scanned_at_ms)})` : 'unknown time';
  $('scan-meta').textContent = `Last scan: ${when}. Read-only, nothing was changed.`;
}

function renderEmpty() {
  $('view-results').innerHTML = `
    <div class="bento solo">${heroHtml()}</div>
    <div class="points">
      <div class="point">${sticker('hand')}<h2>You pick</h2><p>Nothing is deleted until you tick it and confirm.</p></div>
      <div class="point">${sticker('search')}<h2>Checked again</h2><p>Items in use or changed since the scan are left alone.</p></div>
      <div class="point">${sticker('undo')}<h2>Undo</h2><p>Items go to the Recycle Bin unless you choose otherwise.</p></div>
    </div>`;
  updateHero();
}

function itemRow(f) {
  const done = S.results.get(f.number);
  const checked = S.selected.has(f.number) && !done;
  const notes = (f.notes || []).map((n) => `<div class="item-note">${icon('i-alert')}<span>${esc(n)}</span></div>`).join('');
  const unreadable = f.unreadable ? `<div class="item-note">${icon('i-alert')}<span>${f.unreadable} files could not be read (may need administrator access).</span></div>` : '';
  const badge = done
    ? `<span class="badge ${done.cls}">${icon(done.icon)}${esc(done.text)}</span>`
    : `<span class="badge">${esc(LABELS[f.category] || f.category)}</span>`;
  const id = `it-${f.number}`;
  return `
    <label class="item ${done ? 'is-done' : ''}" for="${id}">
      <input type="checkbox" id="${id}" data-num="${f.number}" ${checked ? 'checked' : ''}
        ${done ? 'disabled data-locked="1"' : ''} aria-describedby="${id}-why">
      ${sticker(f.category)}
      <div class="item-main">
        <div class="item-title">${esc(title(f))} ${badge}</div>
        <div class="item-path mono">${esc(f.path)}</div>
        <div class="item-why" id="${id}-why">${esc(f.why)}</div>
        ${notes}${unreadable}
      </div>
      <div class="item-side">
        <div class="item-size"><strong>${size(f.bytes)}</strong><span>${age(f.last_changed_days)}</span></div>
        <button type="button" class="icon-btn" data-open="${esc(f.path)}" aria-label="Show ${esc(title(f))} in Explorer" title="Show in Explorer">${icon('i-folder')}</button>
      </div>
    </label>`;
}

function panel(kind, heading, sub, items, tools) {
  if (!items.length) return '';
  return `
    <div class="panel ${kind}">
      <div class="panel-head">
        <div><h2>${heading}</h2><p class="muted">${sub}</p></div>
        <div class="panel-tools">${tools || ''}</div>
      </div>
      ${items.map(itemRow).join('')}
    </div>`;
}

function renderResults() {
  const r = S.report;
  if (!r) { renderEmpty(); return; }
  const safe = r.findings.filter((f) => f.risk === 'safe');
  const review = r.findings.filter((f) => f.risk === 'review');
  const info = r.findings.filter((f) => f.risk === 'info_only');
  const open = (xs) => xs.filter((f) => !S.results.has(f.number));

  const tools = (kind) => `
    <button type="button" class="btn btn-ghost" data-all="${kind}">Select all</button>
    <button type="button" class="btn btn-ghost" data-none="${kind}">Clear</button>`;

  const infoPanel = info.length ? `
    <div class="panel">
      <div class="panel-head"><div><h2>Not worth deleting</h2>
        <p class="muted">Shown so you know where the space is. Windows and games rebuild these, and may stutter while they do.</p></div></div>
      ${info.map((f) => `
        <div class="info-row">${sticker(f.category)}
          <div><div>${esc(title(f))}</div><div class="mono muted">${esc(f.path)}</div></div>
          <strong>${size(f.bytes)}</strong>
          <button type="button" class="icon-btn" data-open="${esc(f.path)}" aria-label="Show in Explorer" title="Show in Explorer">${icon('i-folder')}</button>
        </div>`).join('')}
    </div>` : '';

  const warnings = r.warnings && r.warnings.length ? `
    <div class="panel">
      <div class="panel-head"><div><h2>${icon('i-info')}Notes from the scan</h2></div></div>
      <ul class="warnings">${r.warnings.map((w) => `<li>${esc(w)}</li>`).join('')}</ul>
    </div>` : '';

  const tile = (kind, heading, art, xs) => `
    <div class="tile ${kind}"><h2>${heading}</h2><div class="tile-value" data-size="${total(xs)}">0 B</div>
      <div>${count(xs.length)}</div>${sticker(art)}</div>`;

  $('view-results').innerHTML = `
    <div class="bento">${heroHtml()}
      ${tile('safe', 'Safe to remove', 'check', open(safe))}
      ${tile('review', 'Check first', 'search', open(review))}
    </div>
    ${panel('safe', 'Safe to remove', 'Ticked for you. Installers, temp files and crash reports that can be downloaded or created again.', safe, tools('safe'))}
    ${panel('review', 'Check first', 'Not ticked. Probably left by apps you removed, but they may hold settings or saves. Look before you tick.', review, tools('review'))}
    ${infoPanel}
    ${warnings}`;
  updateHero();
  for (const el of document.querySelectorAll('.tile-value')) countTo(el, Number(el.dataset.size));
  updateBar();
}

function renderLarge() {
  const r = S.report;
  const el = $('view-large');
  if (!r) { el.innerHTML = '<div class="empty"><h2>No scan yet</h2><p class="muted">Run a full scan to measure the biggest folders.</p></div>'; return; }
  const xs = r.large_folders || [];
  if (!xs.length) {
    el.innerHTML = `<div class="empty">${sticker('drive')}<h2>No big folders listed</h2>
      <p class="muted">Either no folder is over 1 GB, or the last scan was a quick scan, which skips this. Run a full scan to measure them.</p>
      <div><button type="button" class="btn btn-primary" data-scan="full">${icon('i-refresh')}Full scan</button></div></div>`;
    return;
  }
  const driveOf = (p) => String(p).slice(0, 2).toUpperCase();
  const drives = [...new Set(xs.map((f) => driveOf(f.path)))].sort();
  const tint = (p) => `d${drives.indexOf(driveOf(p)) % 4}`;
  const max = Math.max(...xs.map((f) => f.bytes), 1);
  el.innerHTML = `
    <div class="panel">
      <div class="panel-head"><div><p class="muted">For you to judge. These are never offered for deletion; open them in Explorer to look inside.</p></div>
        <div class="keys">${drives.map((d) => `<span><i class="key ${tint(d)}"></i>${esc(d)}</span>`).join('')}</div></div>
      ${xs.map((f) => `
        <div class="bar-row">
          <div><div class="mono">${esc(f.path)}</div>
            ${f.why ? `<div class="muted">${esc(f.why)}</div>` : ''}
            <div class="bar ${tint(f.path)}"><span data-pct="${Math.max(1, Math.round((f.bytes / max) * 100))}"></span></div></div>
          <strong>${size(f.bytes)}</strong>
          <button type="button" class="icon-btn" data-open="${esc(f.path)}" aria-label="Show in Explorer" title="Show in Explorer">${icon('i-folder')}</button>
        </div>`).join('')}
    </div>`;
  // Set through the style object: the window's security policy blocks inline style attributes.
  for (const s of el.querySelectorAll('.bar > span')) s.style.width = `${s.dataset.pct}%`;
}

function growBars() {
  if (calm()) return;
  document.querySelectorAll('.bar > span').forEach((s, i) => s.animate(
    [{ width: '0%' }, { width: `${s.dataset.pct}%` }],
    { duration: 750, delay: i * 45, easing: 'cubic-bezier(.3,1.3,.5,1)', fill: 'backwards' }));
}

async function renderLog() {
  const el = $('view-log');
  try {
    const log = await invoke('read_log');
    el.innerHTML = `
      <div class="panel">
        <div class="panel-head"><div><p class="muted mono">${esc(log.path)}</p></div>
          <div class="panel-tools"><button type="button" class="btn btn-ghost" id="log-refresh">${icon('i-refresh')}Refresh</button></div></div>
        ${log.text.trim()
          ? `<pre class="log" tabindex="0">${esc(log.text)}</pre>`
          : '<div class="empty"><p class="muted">Nothing has been deleted yet.</p></div>'}
      </div>`;
    const pre = el.querySelector('.log');
    if (pre) pre.scrollTop = pre.scrollHeight;
    $('log-refresh').onclick = renderLog;
  } catch (e) {
    showBanner('error', esc(e));
  }
}

function renderAll() {
  renderMeta();
  renderResults();
  renderLarge();
  if (S.view === 'log') renderLog();
  if (S.report && scanIsOld()) {
    showBanner('warn', 'This scan is more than 24 hours old. Scan again before cleaning.');
  }
}

// ---------- selection and action bar ----------

function findingBy(num) {
  return S.report && S.report.findings.find((f) => f.number === num);
}

function updateBar() {
  const bar = $('actionbar');
  const show = S.view === 'results' && !!S.report && S.report.findings.some((f) => f.number);
  bar.hidden = !show;
  if (!show) return;
  const picked = [...S.selected].map(findingBy).filter(Boolean);
  const bytes = picked.reduce((a, f) => a + f.bytes, 0);
  const perm = $('permanent').checked;
  $('sel-label').textContent = picked.length ? `${picked.length} selected, ${size(bytes)}` : 'Nothing selected';
  $('sel-mode').textContent = perm
    ? 'Deleted permanently. This can\'t be undone.'
    : 'Goes to the Recycle Bin, so you can restore it';
  bar.classList.toggle('danger', perm);
  const btn = $('btn-clean');
  btn.disabled = S.busy || !picked.length || scanIsOld();
  btn.className = `btn ${perm ? 'btn-danger' : 'btn-primary'}`;
}

function defaultSelection() {
  S.selected = new Set(S.report.findings.filter((f) => f.risk === 'safe' && f.number).map((f) => f.number));
}

// ---------- actions ----------

async function doScan(quick) {
  if (S.busy) return;
  hideBanner();
  S.happy = false;
  setBusy('scan', quick ? 'Quick scan' : 'Full scan');
  let ok = false;
  try {
    S.report = await invoke('run_scan', { quick });
    ok = true;
    S.results = new Map();
    $('permanent').checked = false;
    defaultSelection();
  } catch (e) {
    showBanner('error', esc(e));
  } finally {
    setBusy('');
  }
  if (ok) renderAll();
}

function confirmRows(plan) {
  const rows = plan.items.map((i) => {
    const f = findingBy(i.number);
    const extra = [];
    if (i.keep_folder) extra.push('Only what is inside goes; the folder stays.');
    if (i.changed_inside) extra.push(`${i.changed_inside} things changed after the scan will be left alone.`);
    if (i.blocked) extra.push(`Will be skipped: ${i.blocked}.`);
    for (const n of i.notes || []) extra.push(n);
    return `<div class="dlg-row">${sticker(f && f.category)}<div><div class="name">${esc(f ? title(f) : baseName(i.path))}</div>
      <div class="mono">${esc(i.path)}</div>${extra.map((x) => `<div class="why">${esc(x)}</div>`).join('')}</div>
      <strong>${size(i.bytes)}</strong></div>`;
  }).join('');
  const skipped = plan.skipped.map((s) => `<div class="dlg-row">${sticker('large_folder')}<div><div class="mono">${esc(s.path)}</div>
      <div class="why">${esc(s.reason)}</div></div><span class="badge">Left alone</span></div>`).join('');
  return `
    ${plan.items.length ? `<div class="dlg-group"><h3>Will be cleaned</h3>${rows}
      <div class="dlg-total"><span>Total</span><span>${size(plan.bytes)}</span></div></div>` : ''}
    ${plan.skipped.length ? `<div class="dlg-group"><h3>Left alone after checking again</h3>${skipped}</div>` : ''}`;
}

async function startClean() {
  if (S.busy || !S.selected.size) return;
  hideBanner();
  const perm = $('permanent').checked;
  setBusy('check', 'Checking your picks again');
  let plan;
  try {
    plan = await invoke('prepare_clean', { numbers: [...S.selected].sort((a, b) => a - b) });
  } catch (e) {
    showBanner('error', esc(e));
    return;
  } finally {
    setBusy('');
  }
  S.plan = plan;
  const n = plan.items.length;
  const go = $('confirm-go');
  $('confirm-ack').checked = false;
  $('confirm-ack-row').hidden = !(perm && n);
  if (!n) {
    $('confirm-title').textContent = 'Nothing can be cleaned';
    $('confirm-sub').textContent = 'Every picked item changed or was refused when checked again. Scan again to see the current state.';
    go.hidden = true;
  } else {
    go.hidden = false;
    $('confirm-title').textContent = perm
      ? `Permanently delete ${n} ${n === 1 ? 'item' : 'items'}?`
      : `Move ${n} ${n === 1 ? 'item' : 'items'} to the Recycle Bin?`;
    $('confirm-sub').textContent = perm
      ? 'They will not go to the Recycle Bin. Files in use are left alone.'
      : 'You can restore them from the Recycle Bin. Files in use are left alone.';
    go.textContent = perm ? `Delete ${size(plan.bytes)} permanently` : `Move ${size(plan.bytes)} to Recycle Bin`;
    go.className = `btn ${perm ? 'btn-danger' : 'btn-primary'}`;
    go.disabled = perm;
  }
  $('confirm-body').innerHTML = (perm && n
    ? `<div class="dlg-warn">${icon('i-alert')}<span>Permanent delete can't be undone.</span></div>` : '') + confirmRows(plan);
  go.dataset.perm = perm ? '1' : '0';
  $('dlg-confirm').showModal();
  $('confirm-cancel').focus();
}

async function runClean() {
  const perm = $('confirm-go').dataset.perm === '1';
  $('dlg-confirm').close('go');
  setBusy('clean', perm ? 'Deleting permanently' : 'Moving to the Recycle Bin');
  let out;
  try {
    out = await invoke('run_clean', { permanent: perm });
  } catch (e) {
    showBanner('error', esc(e));
    return;
  } finally {
    setBusy('');
  }
  showDone(out);
}

function problemText(r) {
  const parts = r.problems ? [r.problems] : [];
  if (r.declined) parts.push('you chose not to delete permanently');
  return parts.join(', ');
}

function showDone(out) {
  // Permanent delete is a one-time choice; go back to the Recycle Bin for the next clean.
  $('permanent').checked = false;
  const verb = out.permanent ? 'Deleted' : 'Moved';
  const rows = out.results.map((r) => {
    const f = findingBy(r.number);
    const why = problemText(r);
    let badge;
    if (r.status === 'done') {
      badge = `<span class="badge ok">${icon('i-check')}${verb}</span>`;
      S.results.set(r.number, { cls: 'ok', icon: 'i-check', text: out.permanent ? 'Deleted' : 'In Recycle Bin' });
    } else if (r.status === 'partly') {
      badge = `<span class="badge part">${icon('i-half')}Partly cleaned</span>`;
      S.results.set(r.number, { cls: 'part', icon: 'i-half', text: 'Partly cleaned' });
    } else {
      badge = `<span class="badge bad">${icon('i-x')}Not cleaned</span>`;
    }
    S.selected.delete(r.number);
    return `<div class="dlg-row">${sticker(f && f.category)}<div><div class="name">${esc(f ? title(f) : baseName(r.path))}</div>
      <div class="why">${size(r.removed)} ${verb.toLowerCase()}${why ? `. ${r.status === 'done' ? 'Skipped' : 'Left alone'}: ${esc(why)}.` : ''}</div>
      ${(r.status !== 'done' ? r.examples : []).map((x) => `<div class="why mono">${esc(x)}</div>`).join('')}</div>${badge}</div>`;
  }).join('');
  const skipped = out.skipped.map((s) => `<div class="dlg-row">${sticker('large_folder')}<div><div class="mono">${esc(s.path)}</div>
    <div class="why">${esc(s.reason)}</div></div><span class="badge">Left alone</span></div>`).join('');
  const freed = out.free_space.map((d) => `${esc(d.drive)} now has ${size(d.after)} free (was ${size(d.before)})`).join('. ');

  $('done-title').textContent = out.removed
    ? `${verb} ${size(out.removed)}${out.permanent ? ' permanently' : ' to the Recycle Bin'}`
    : 'Nothing was removed';
  $('done-sub').textContent = out.permanent
    ? (freed || 'The space is free now.')
    : 'The space is freed when you empty the Recycle Bin. Until then, everything can be restored.';
  $('done-body').innerHTML = `
    ${rows ? `<div class="dlg-group"><h3>Results</h3>${rows}</div>` : ''}
    ${skipped ? `<div class="dlg-group"><h3>Left alone after checking again</h3>${skipped}</div>` : ''}`;
  saveResults();
  S.happy = out.removed > 0;
  renderResults();
  const scene = $('done-scene');
  scene.classList.toggle('plain', !S.happy);
  scene.innerHTML = raccoon(S.happy ? 'happy' : 'idle');
  $('dlg-done').showModal();
  if (S.happy) confetti(scene);
  $('done-close').focus();
}

// Remember what was cleaned from this scan, so reopening the window still shows it.
function resultsKey() { return `cleaned:${S.report ? S.report.scanned_at_ms : 0}`; }
function saveResults() {
  try {
    for (const k of Object.keys(localStorage)) if (k.startsWith('cleaned:') && k !== resultsKey()) localStorage.removeItem(k);
    localStorage.setItem(resultsKey(), JSON.stringify([...S.results]));
  } catch { /* only a display nicety */ }
}
function loadResults() {
  try { S.results = new Map(JSON.parse(localStorage.getItem(resultsKey()) || '[]')); } catch { S.results = new Map(); }
  for (const n of S.results.keys()) S.selected.delete(n);
}

// ---------- updates ----------

async function checkUpdate() {
  if (S.busy) return;
  hideBanner();
  setBusy('update', 'Looking for a new version');
  let u;
  try {
    u = await invoke('check_update');
  } catch (e) {
    showBanner('warn', esc(e));
    return;
  } finally {
    setBusy('');
  }
  if (!u) {
    showBanner('ok', 'You have the newest version.');
    return;
  }
  $('update-title').textContent = `Version ${u.version} is available`;
  $('update-sub').textContent = `You have ${u.current}. PC Clean closes, updates and opens again. Your log and last scan are kept.`;
  $('update-notes').textContent = u.notes;
  $('dlg-update').showModal();
  $('update-go').focus();
}

async function installUpdate() {
  $('dlg-update').close();
  setBusy('update', 'Downloading the update');
  try {
    await invoke('install_update'); // On success the installer closes this window.
  } catch (e) {
    showBanner('error', esc(e));
  } finally {
    setBusy('');
  }
}

// ---------- events ----------

document.addEventListener('click', (e) => {
  const t = e.target.closest('button');
  if (!t) return;
  if (t.dataset.view) setView(t.dataset.view);
  else if (t.dataset.scan) doScan(t.dataset.scan === 'quick');
  else if (t.dataset.open !== undefined) {
    e.preventDefault();
    invoke('show_in_explorer', { path: t.dataset.open }).catch((err) => showBanner('error', esc(err)));
  } else if (t.dataset.all || t.dataset.none) {
    const risk = t.dataset.all || t.dataset.none;
    let flown = 0;
    for (const f of S.report.findings) {
      if (S.busy || f.risk !== risk || !f.number || S.results.has(f.number)) continue;
      const on = !!t.dataset.all;
      if (S.selected.has(f.number) === on) continue;
      if (on) S.selected.add(f.number); else S.selected.delete(f.number);
      $(`it-${f.number}`).checked = on;
      if (flown < 6) fly(f.number, on, flown++ * 70);
    }
    updateBar();
  }
});

document.addEventListener('change', (e) => {
  const t = e.target;
  if (t.dataset && t.dataset.num) {
    const n = Number(t.dataset.num);
    if (t.checked) S.selected.add(n); else S.selected.delete(n);
    updateBar();
    fly(n, t.checked);
  }
});

$('btn-quick').onclick = () => doScan(true);
$('btn-full').onclick = () => doScan(false);
$('permanent').onchange = updateBar;
$('btn-clean').onclick = startClean;
$('confirm-ack').onchange = () => { $('confirm-go').disabled = !$('confirm-ack').checked; };
$('confirm-go').onclick = runClean;
$('confirm-cancel').onclick = () => $('dlg-confirm').close('cancel');
$('dlg-confirm').addEventListener('close', () => {
  if ($('dlg-confirm').returnValue !== 'go') invoke('cancel_clean').catch(() => {});
  $('dlg-confirm').returnValue = '';
});
$('btn-update').onclick = checkUpdate;
$('update-go').onclick = installUpdate;
$('done-log').onclick = () => { $('dlg-done').close(); setView('log'); };

// The raccoon calms down once the results are closed.
$('dlg-done').addEventListener('close', () => {
  setTimeout(() => { S.happy = false; updateHero(); }, 2500);
});
$('content').addEventListener('scroll', () => { if (S.busy) placeProgress(); }, { passive: true });

listen('progress', (e) => {
  $('progress-detail').textContent = e.payload;
  const sub = $('hero-sub');
  if (sub && S.busy && S.busy !== 'update') { sub.textContent = e.payload; sub.classList.add('path'); }
});

// ---------- start ----------

for (const el of document.querySelectorAll('[data-art]')) {
  el.insertAdjacentHTML('afterbegin', el.dataset.art === 'bag' ? BAG : sticker(el.dataset.art));
}

(async () => {
  window.__TAURI__.app.getVersion().then((v) => { $('app-version').textContent = `PC Clean ${v}`; }).catch(() => {});
  try {
    S.report = await invoke('last_scan');
    if (S.report) { defaultSelection(); loadResults(); }
  } catch (e) {
    showBanner('error', esc(e));
  }
  renderAll();
})();
