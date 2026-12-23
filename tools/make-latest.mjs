// Writes latest.json, which "Check for updates" reads from the newest GitHub release.
// Usage: node tools/make-latest.mjs <tag> <installer> <owner/repo> <output file>
// Reads <installer>.sig, and the notes for this version from CHANGELOG.md.
import { readFileSync, writeFileSync } from 'node:fs';
import { basename } from 'node:path';

const [tag, installer, repo, out] = process.argv.slice(2);
if (!out) throw new Error('Usage: make-latest.mjs <tag> <installer> <owner/repo> <output file>');
const version = tag.replace(/^v/, '');
const configured = JSON.parse(readFileSync('app/tauri.conf.json', 'utf8')).version;
if (version !== configured) throw new Error(`Tag ${tag} does not match version ${configured} in app/tauri.conf.json`);

const sections = readFileSync('CHANGELOG.md', 'utf8').replace(/\r\n/g, '\n').split(/^## /m);
const section = sections.find((s) => s.split('\n')[0].trim() === version);
if (!section) throw new Error(`CHANGELOG.md has no section for ${version}`);
// Join wrapped lines, so each point is one line in the window.
const notes = section.slice(section.indexOf('\n')).trim().replace(/\n +/g, ' ').replace(/\*\*/g, '');

const name = basename(installer);
if (/[^\w.-]/.test(name)) throw new Error(`GitHub would rename "${name}"; use only letters, digits, . _ and -`);
writeFileSync(out, JSON.stringify({
  version,
  notes,
  pub_date: new Date().toISOString(),
  platforms: {
    'windows-x86_64': {
      signature: readFileSync(`${installer}.sig`, 'utf8').trim(),
      url: `https://github.com/${repo}/releases/download/${tag}/${name}`,
    },
  },
}, null, 2));
