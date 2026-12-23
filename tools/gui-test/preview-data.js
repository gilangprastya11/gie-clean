// Stands in for the Rust side in preview.mjs: made-up results, and nothing is ever deleted.
(() => {
  const MB = 1048576, user = 'C:\\Users\\tester\\';
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  const item = (number, category, risk, path, mb, days, why, notes = []) =>
    ({ number, category, risk, path, bytes: mb * MB, last_changed_days: days, why, notes, unreadable: 0 });
  const report = {
    scanned_at_ms: Date.now() - 6e5, warnings: [],
    findings: [
      item(1, 'used_installer', 'safe', `${user}Downloads\\Programs\\DiscordSetup.exe`, 118, 40, 'Installer for Discord, which is already installed.'),
      item(2, 'nvidia_installer', 'safe', 'C:\\ProgramData\\NVIDIA Corporation\\NVIDIA App\\UpdateFramework\\ota-artifacts\\grd', 3990, 12, 'Driver installers already used. NVIDIA downloads new ones when needed.'),
      item(3, 'temp_files', 'safe', `${user}AppData\\Local\\Temp`, 640, 0, 'Temporary files. Apps recreate what they need; files still in use will be skipped.'),
      item(4, 'crash_dumps', 'safe', 'C:\\ProgramData\\AntiCheatExpert\\CrashDumps', 86, 40, 'Crash reports, only useful to the maker of the app.'),
      item(5, 'steam_leftover', 'review', 'D:\\Steam\\steamapps\\common\\Old Game', 15360, 210, 'Steam no longer lists this game.', ['Holds a SaveGames folder. Check it for saves first.']),
      item(6, 'app_leftover', 'review', `${user}AppData\\Roaming\\Plexo`, 240, 90, 'No installed app matches this folder.'),
      item(null, 'cache', 'info_only', `${user}AppData\\Local\\D3DSCache`, 4812, 0, ''),
      item(null, 'cache', 'info_only', `${user}AppData\\Local\\NVIDIA\\DXCache`, 3380, 0, ''),
    ],
    large_folders: [['D:\\Steam\\steamapps\\common\\Big Game', 98000], [`${user}AppData\\Local\\Packages`, 41000], ['D:\\Videos', 30500],
      ['C:\\Program Files\\Editor', 12000], [`${user}Downloads`, 4200]].map(([path, mb]) => ({ path, bytes: mb * MB, why: '' })),
  };
  const sum = (xs) => xs.reduce((a, x) => a + x.bytes, 0);
  let progress = () => {}, picked = [];
  const commands = {
    last_scan: () => (location.search === '?empty' ? null : report),
    run_scan: async () => {
      for (const f of ['Packages', 'Programs', 'Temp', 'NVIDIA', 'Discord', 'Steam', 'Plexo', 'Google']) {
        progress({ payload: `Measuring ${user}AppData\\Local\\${f}` });
        await wait(330);
      }
      report.scanned_at_ms = Date.now();
      return report;
    },
    prepare_clean: async ({ numbers }) => {
      await wait(500);
      picked = report.findings.filter((f) => numbers.includes(f.number));
      return { bytes: sum(picked), skipped: [], items: picked.map((f) => ({ ...f, keep_folder: f.number === 3, blocked: f.number === 3 ? '30 in use by Google Chrome, Discord' : '' })) };
    },
    run_clean: async ({ permanent }) => {
      for (const f of picked) { progress({ payload: `Deleting ${f.path}` }); await wait(2600 / picked.length); }
      return { permanent, removed: sum(picked), skipped: [], free_space: [],
        results: picked.map((f) => ({ number: f.number, path: f.path, removed: f.bytes, status: 'done', problems: f.number === 3 ? '30 in use by Google Chrome, Discord' : '', examples: [] })) };
    },
    cancel_clean: () => {},
    read_log: () => ({ path: `${user}AppData\\Local\\PC Clean\\data\\deletions.log`, text: '' }),
    check_update: async () => { await wait(500); return { version: '9.9.9', current: '0.4.0', notes: '- An example update' }; },
    install_update: () => wait(3000),
    show_in_explorer: () => {},
  };
  window.__TAURI__ = {
    core: { invoke: async (name, args) => commands[name](args) },
    event: { listen: (_, fn) => { progress = fn; } },
    app: { getVersion: async () => '0.4.0' },
  };
})();
