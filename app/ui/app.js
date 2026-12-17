// PC Clean desktop window. Shows results and asks; the Rust side does all checking and deleting.
'use strict';

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, fn) => window.__TAURI__.event.listen(ev, fn);

const MAX_SCAN_AGE_MS = 24 * 60 * 60 * 1000;

const S = {
  report: null,          // last ScanReport
  selected: new Set(),   // picked item numbers
  results: new Map(),    // number -> {status, text} after cleaning
  busy: false,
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
  b.innerHTML = `${icon(kind === 'error' ? 'i-x' : 'i-alert')}<div>${html}</div>
    <button type="button" class="icon-btn banner-close" aria-label="Close message">${icon('i-x')}</button>`;
  b.hidden = false;
  b.querySelector('.banner-close').onclick = () => { b.hidden = true; };
}
function hideBanner() { $('banner').hidden = true; }

function setBusy(on, titleText) {
  S.busy = on;
  $('progress').hidden = !on;
  if (on) { $('progress-title').textContent = titleText; $('progress-detail').textContent = ''; }
  for (const id of ['btn-quick', 'btn-full']) $(id).disabled = on;
  updateBar();
  for (const el of document.querySelectorAll('#view-results input[type="checkbox"]')) {
    el.disabled = on || el.dataset.locked === '1';
  }
}

// ---------- views ----------

function setView(v) {
  S.view = v;
  for (const b of document.querySelectorAll('.nav-item')) {
    if (b.dataset.view === v) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  }
  $('view-results').hidden = v !== 'results';
  $('view-large').hidden = v !== 'large';
  $('view-log').hidden = v !== 'log';
  $('view-title').textContent = { results: 'Scan results', large: 'Biggest folders', log: 'Deletion log' }[v];
  if (v === 'log') renderLog();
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
    <div class="empty">
      ${icon('i-search', 'ic big-ic')}
      <h2>See what is really using your space</h2>
      <p class="muted">PC Clean looks for forgotten installers, folders left by removed apps and games,
        old Steam backups, NVIDIA installer files and temp files. Scanning only reads, it never deletes.</p>
      <div class="row-actions">
        <button type="button" class="btn btn-primary" data-scan="full">${icon('i-refresh')}Full scan</button>
        <button type="button" class="btn btn-secondary" data-scan="quick">${icon('i-zap')}Quick scan</button>
      </div>
      <div class="points">
        <div class="point"><strong>You pick</strong><span class="muted">Nothing is deleted until you tick it and confirm.</span></div>
        <div class="point"><strong>Checked again</strong><span class="muted">Items in use or changed since the scan are left alone.</span></div>
        <div class="point"><strong>Undo</strong><span class="muted">Items go to the Recycle Bin unless you choose otherwise.</span></div>
      </div>
    </div>`;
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
    <div class="panel">
      <div class="panel-head">
        <div><h2><span class="dot ${kind}"></span>${heading}</h2><p class="muted">${sub}</p></div>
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
  const sum = (xs) => xs.reduce((a, f) => a + f.bytes, 0);

  const tools = (kind) => `
    <button type="button" class="btn btn-ghost" data-all="${kind}">Select all</button>
    <button type="button" class="btn btn-ghost" data-none="${kind}">Clear</button>`;

  const infoPanel = info.length ? `
    <div class="panel">
      <div class="panel-head"><div><h2><span class="dot info"></span>Not worth deleting</h2>
        <p class="muted">Shown so you know where the space is. Windows and games rebuild these, and may stutter while they do.</p></div></div>
      ${info.map((f) => `
        <div class="info-row">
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

  const nothing = !safe.length && !review.length ? `
    <div class="empty">${icon('i-check', 'ic big-ic')}<h2>Nothing to clean</h2>
      <p class="muted">The scan found no forgotten installers, leftovers or temp files worth removing.</p></div>` : '';

  $('view-results').innerHTML = `
    <div class="cards">
      <div class="card"><div class="card-label"><span class="dot safe"></span>Safe to remove</div>
        <div class="card-value">${size(sum(safe))}</div>
        <div class="muted">${safe.length} ${safe.length === 1 ? 'item' : 'items'}, can be downloaded or created again</div></div>
      <div class="card"><div class="card-label"><span class="dot review"></span>Check first</div>
        <div class="card-value">${size(sum(review))}</div>
        <div class="muted">${review.length} ${review.length === 1 ? 'item' : 'items'}, probably unneeded</div></div>
      <div class="card"><div class="card-label"><span class="dot sel"></span>Selected</div>
        <div class="card-value" id="card-sel">0 B</div>
        <div class="muted" id="card-sel-sub">nothing selected</div></div>
    </div>
    ${nothing}
    ${panel('safe', 'Safe to remove', 'Ticked for you. Installers, temp files and crash reports that can be downloaded or created again.', safe, tools('safe'))}
    ${panel('review', 'Check first', 'Not ticked. Probably left by apps you removed, but they may hold settings or saves. Look before you tick.', review, tools('review'))}
    ${infoPanel}
    ${warnings}`;
  updateBar();
}

function renderLarge() {
  const r = S.report;
  const el = $('view-large');
  if (!r) { el.innerHTML = '<div class="empty"><h2>No scan yet</h2><p class="muted">Run a full scan to measure the biggest folders.</p></div>'; return; }
  const xs = r.large_folders || [];
  if (!xs.length) {
    el.innerHTML = `<div class="empty">${icon('i-drive', 'ic big-ic')}<h2>No big folders listed</h2>
      <p class="muted">Either no folder is over 1 GB, or the last scan was a quick scan, which skips this. Run a full scan to measure them.</p>
      <div class="row-actions"><button type="button" class="btn btn-primary" data-scan="full">${icon('i-refresh')}Full scan</button></div></div>`;
    return;
  }
  const max = Math.max(...xs.map((f) => f.bytes), 1);
  el.innerHTML = `
    <div class="panel">
      <div class="panel-head"><div><h2>Biggest folders</h2>
        <p class="muted">For you to judge. These are never offered for deletion; open them in Explorer to look inside.</p></div></div>
      ${xs.map((f) => `
        <div class="bar-row">
          <div><div class="mono">${esc(f.path)}</div>
            ${f.why ? `<div class="muted">${esc(f.why)}</div>` : ''}
            <div class="bar"><span data-pct="${Math.max(1, Math.round((f.bytes / max) * 100))}"></span></div></div>
          <strong>${size(f.bytes)}</strong>
          <button type="button" class="icon-btn" data-open="${esc(f.path)}" aria-label="Show in Explorer" title="Show in Explorer">${icon('i-folder')}</button>
        </div>`).join('')}
    </div>`;
  // Set through the style object: the window's security policy blocks inline style attributes.
  for (const s of el.querySelectorAll('.bar > span')) s.style.width = `${s.dataset.pct}%`;
}

async function renderLog() {
  const el = $('view-log');
  try {
    const log = await invoke('read_log');
    el.innerHTML = `
      <div class="panel">
        <div class="panel-head"><div><h2>Deletion log</h2><p class="muted mono">${esc(log.path)}</p></div>
          <div class="panel-tools"><button type="button" class="btn btn-ghost" id="log-refresh">${icon('i-refresh')}Refresh</button></div></div>
        ${log.text.trim()
          ? `<pre class="log" tabindex="0">${esc(log.text)}</pre>`
          : '<div class="empty flat"><p class="muted">Nothing has been deleted yet.</p></div>'}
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
  const cs = $('card-sel');
  if (cs) {
    cs.textContent = size(bytes);
    $('card-sel-sub').textContent = picked.length ? `${picked.length} ${picked.length === 1 ? 'item' : 'items'} ticked` : 'nothing selected';
  }
}

function defaultSelection() {
  S.selected = new Set(S.report.findings.filter((f) => f.risk === 'safe' && f.number).map((f) => f.number));
}

// ---------- actions ----------

async function doScan(quick) {
  if (S.busy) return;
  hideBanner();
  setBusy(true, quick ? 'Quick scan (reading only, nothing is changed)' : 'Full scan (reading only, nothing is changed)');
  try {
    S.report = await invoke('run_scan', { quick });
    S.results = new Map();
    $('permanent').checked = false;
    defaultSelection();
    renderAll();
  } catch (e) {
    showBanner('error', esc(e));
  } finally {
    setBusy(false);
  }
}

function confirmRows(plan) {
  const rows = plan.items.map((i) => {
    const f = findingBy(i.number);
    const extra = [];
    if (i.keep_folder) extra.push('Only what is inside goes; the folder stays.');
    if (i.changed_inside) extra.push(`${i.changed_inside} things changed after the scan will be left alone.`);
    for (const n of i.notes || []) extra.push(n);
    return `<div class="dlg-row"><div><div>${esc(f ? title(f) : baseName(i.path))}</div>
      <div class="mono">${esc(i.path)}</div>${extra.map((x) => `<div class="why">${esc(x)}</div>`).join('')}</div>
      <strong>${size(i.bytes)}</strong></div>`;
  }).join('');
  const skipped = plan.skipped.map((s) => `<div class="dlg-row"><div><div class="mono">${esc(s.path)}</div>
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
  setBusy(true, 'Checking the picked items again (nothing is deleted yet)');
  let plan;
  try {
    plan = await invoke('prepare_clean', { numbers: [...S.selected].sort((a, b) => a - b) });
  } catch (e) {
    showBanner('error', esc(e));
    return;
  } finally {
    setBusy(false);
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
  setBusy(true, perm ? 'Deleting permanently' : 'Moving to the Recycle Bin');
  let out;
  try {
    out = await invoke('run_clean', { permanent: perm });
  } catch (e) {
    showBanner('error', esc(e));
    return;
  } finally {
    setBusy(false);
  }
  showDone(out);
}

function problemText(r) {
  const parts = [];
  if (r.in_use) parts.push(`${r.in_use} in use`);
  if (r.denied) parts.push(`${r.denied} need administrator access`);
  if (r.other) parts.push(`${r.other} other problems`);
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
    return `<div class="dlg-row"><div><div>${esc(f ? title(f) : baseName(r.path))}</div>
      <div class="why">${size(r.removed)} ${verb.toLowerCase()}${why ? `. Left alone: ${esc(why)}.` : ''}</div>
      ${(r.status !== 'done' ? r.examples : []).map((x) => `<div class="why mono">${esc(x)}</div>`).join('')}</div>${badge}</div>`;
  }).join('');
  const skipped = out.skipped.map((s) => `<div class="dlg-row"><div><div class="mono">${esc(s.path)}</div>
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
  renderResults();
  $('dlg-done').showModal();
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
    for (const f of S.report.findings) {
      if (f.risk !== risk || !f.number || S.results.has(f.number)) continue;
      if (t.dataset.all) S.selected.add(f.number); else S.selected.delete(f.number);
    }
    renderResults();
  }
});

document.addEventListener('change', (e) => {
  const t = e.target;
  if (t.dataset && t.dataset.num) {
    const n = Number(t.dataset.num);
    if (t.checked) S.selected.add(n); else S.selected.delete(n);
    updateBar();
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
$('done-log').onclick = () => { $('dlg-done').close(); setView('log'); };

listen('progress', (e) => { $('progress-detail').textContent = e.payload; });

// ---------- start ----------

(async () => {
  try {
    S.report = await invoke('last_scan');
    if (S.report) { defaultSelection(); loadResults(); }
  } catch (e) {
    showBanner('error', esc(e));
  }
  renderAll();
})();
