// All drawings in the window, as SVG code. Colours are SVG attributes, because the window's
// security policy blocks inline style attributes. Movement is in style.css and app.js.
'use strict';

const INK = '#16181D';

// Small stickers, one per kind of finding plus a few for the interface. 48 x 48.
const STICKERS = {
  // cardboard box: installers
  used_installer: `
    <path d="M7 17 24 9l17 8v19l-17 8-17-8z" fill="#E9A65B"/><path d="M24 25v19l17-8V17z" fill="#C9813A"/>
    <path d="M7 17 24 9l17 8-17 8z" fill="#F7C98B"/><path d="m15 13 17 8v7l-4-2-4 1v-2" fill="#F4622E" stroke-width="2"/>
    <path d="M24 25v19M7 17l17 8 17-8"/>`,
  // ghost: folders left by apps that are gone
  app_leftover: `
    <path d="M9 41V22C9 12 15 6 24 6s15 6 15 16v19l-5-4-5 4-5-4-5 4-5-4z" fill="#C9B6FF"/>
    <ellipse cx="18.500" cy="21" rx="2.600" ry="3.600" fill="${INK}" stroke="none"/><ellipse cx="29.500" cy="21" rx="2.600" ry="3.600" fill="${INK}" stroke="none"/>
    <ellipse cx="24" cy="29" rx="3" ry="3.500" fill="#7B5BE0" stroke-width="2"/>`,
  // gamepad: games Steam no longer lists
  steam_leftover: `
    <path d="M14 14h20c7 0 11 8 11 17 0 6-6 8-10 3l-3-4H16l-3 4c-4 5-10 3-10-3 0-9 4-17 11-17z" fill="#4AA3F5"/>
    <path d="M15 19v7M11.500 22.500h7"/><circle cx="31" cy="25" r="2.300" fill="#FFCB3D" stroke-width="2"/><circle cx="35.500" cy="20" r="2.300" fill="#F894BF" stroke-width="2"/>`,
  // disc: old backups
  steam_backup: `
    <circle cx="24" cy="24" r="18" fill="#F894BF"/><path d="M24 24 36 11a18 18 0 0 1 6 11z" fill="#FFD9E9" stroke="none"/>
    <circle cx="24" cy="24" r="18"/><circle cx="24" cy="24" r="6" fill="#fff"/><circle cx="24" cy="24" r="1.500" fill="${INK}"/>`,
  // chip: graphics driver files
  nvidia_installer: `
    <path d="M16 5v6M24 5v6M32 5v6M16 37v6M24 37v6M32 37v6M5 16h6M5 24h6M5 32h6M37 16h6M37 24h6M37 32h6"/>
    <rect x="10" y="10" width="28" height="28" rx="5" fill="#3FCF8E"/><rect x="17" y="17" width="14" height="14" rx="3" fill="#FFCB3D"/>`,
  // paper with a bite of time: temp files
  temp_files: `
    <path d="M9 6h19l9 9v27H9z" fill="#fff"/><path d="M28 6v9h9z" fill="#BFE3FF"/><path d="M15 20h12M15 26h8"/>
    <circle cx="33" cy="33" r="9.500" fill="#FFCB3D"/><path d="M33 27.500V33l4 2"/>`,
  // bomb: crash reports
  crash_dumps: `
    <circle cx="21" cy="29" r="15" fill="#4B5466"/><path d="m29 13 6 6-4 4-6-6z" fill="#8E9AAB"/><path d="M34 14c2-5 6-5 8-2" fill="none"/>
    <path d="m43 5 .8 3.200L47 9l-3.200.8L43 13l-.8-3.200L39 9l3.200-.8z" fill="#F4622E" stroke-width="1.500"/>
    <path d="M12 27c1-4 3-6 6-7" stroke="#fff"/>`,
  // jar: caches worth keeping
  cache: `
    <path d="M12 15h24c3 3 4 6 4 10v12c0 4-2 6-6 6H14c-4 0-6-2-6-6V25c0-4 1-7 4-10z" fill="#BFE3FF"/>
    <path d="M9.500 28h29v9c0 3-1.500 4.500-4.500 4.500H14c-3 0-4.500-1.500-4.500-4.500z" fill="#4AA3F5" stroke="none"/>
    <path d="M12 15h24c3 3 4 6 4 10v12c0 4-2 6-6 6H14c-4 0-6-2-6-6V25c0-4 1-7 4-10z"/><rect x="11" y="6" width="26" height="9" rx="3" fill="#F4622E"/>`,
  large_folder: `
    <path d="M5 13c0-2 1-4 4-4h9l5 5h16c3 0 4 2 4 4v19c0 2-1 4-4 4H9c-3 0-4-2-4-4z" fill="#F2A91F"/>
    <path d="M5 21h38v16c0 2-1 4-4 4H9c-3 0-4-2-4-4z" fill="#FFCB3D"/>`,
  search: `
    <path d="m30 30 12 12" stroke-width="9"/><path d="m31 31 11 11" stroke="#F4622E" stroke-width="4"/>
    <circle cx="20" cy="20" r="14" fill="#BFE3FF"/><path d="M12 19c1-4 3-6 7-7" stroke="#fff"/>`,
  drive: `
    <rect x="6" y="6" width="36" height="36" rx="6" fill="#8E9AAB"/><circle cx="24" cy="21" r="11" fill="#E6EBF2"/><circle cx="24" cy="21" r="3" fill="#F4622E"/>
    <path d="m34 34-8-11"/><path d="M12 36h6"/>`,
  notebook: `
    <rect x="9" y="5" width="31" height="38" rx="5" fill="#F894BF"/><rect x="16" y="12" width="17" height="10" rx="2" fill="#fff"/><path d="M5 14h8M5 24h8M5 34h8"/>`,
  rocket: `
    <path d="M15 31c-5 1-7 5-8 10 5-1 9-3 10-8" fill="#FFCB3D"/><path d="M14 21c-4 0-7 3-9 7l8 1M27 34c0 4-3 7-7 9l-1-8" fill="#F4622E"/>
    <path d="M13 29C14 16 24 6 42 6c0 18-10 28-23 29z" fill="#fff"/><path d="M33 7c3-1 6-1 9-1 0 3 0 6-1 9z" fill="#F4622E"/><circle cx="29" cy="19" r="4" fill="#4AA3F5"/>`,
  check: `<circle cx="24" cy="24" r="18" fill="#3FCF8E"/><path d="m15 24 6 7 12-13" stroke-width="5" fill="none"/>`,
  hand: `
    <path d="M14 26V13a3 3 0 0 1 6 0v-4a3 3 0 0 1 6 0v3a3 3 0 0 1 6 0v4a3 3 0 0 1 6 0v14c0 8-5 13-12 13-6 0-9-3-12-8l-6-9c-1-3 3-5 5-3z" fill="#FFCB3D"/>
    <path d="M20 13v10M26 12v11M32 16v7"/>`,
  undo: `<circle cx="24" cy="24" r="18" fill="#4AA3F5"/><path d="M16 21h11a6 6 0 0 1 0 12h-5M21 15l-6 6 6 6" fill="none" stroke="#fff" stroke-width="4"/>`,
};

function sticker(name, cls = '') {
  return `<svg class="sticker ${cls}" viewBox="0 0 48 48" aria-hidden="true" fill="none" stroke="${INK}"
    stroke-width="3" stroke-linecap="round" stroke-linejoin="round">${STICKERS[name] || STICKERS.large_folder}</svg>`;
}

// The bag in the bottom bar that ticked items fly into.
const BAG = `<svg class="sticker bag" id="bag" viewBox="0 0 48 48" aria-hidden="true" stroke="${INK}" stroke-width="3"
  stroke-linecap="round" stroke-linejoin="round" fill="none">
  <path d="M17 15c-3-3-4-6-3-9 3 2 5 2 7 0 2 2 4 2 6 0 2 2 4 2 7 0 1 3 0 6-3 9" fill="#FFB9D6"/>
  <path d="M17 15h14c7 5 11 12 11 19 0 6-4 9-10 9H16c-6 0-10-3-10-9 0-7 4-14 11-19z" fill="#F894BF"/>
  <path d="M15 15.500h18" stroke="#F4622E" stroke-width="4"/><path d="M13 30c0-4 2-7 4-9" stroke="#fff"/></svg>`;

// The raccoon. style.css shows a different face for each mood class:
// is-idle, is-scan, is-toss, is-happy, is-sleep.
function raccoon(mood) {
  return `
  <svg class="raccoon is-${mood}" viewBox="0 0 220 224" aria-hidden="true" fill="none" stroke="${INK}"
    stroke-width="5" stroke-linecap="round" stroke-linejoin="round">
    <g class="r-tail">
      <path d="M150 190c44 4 56-28 40-66" stroke-width="37"/>
      <path d="M150 190c44 4 56-28 40-66" stroke="#9AA7B8" stroke-width="27"/>
      <path d="M150 190c44 4 56-28 40-66" stroke="#4B5466" stroke-width="27" stroke-linecap="butt" stroke-dasharray="13 15" stroke-dashoffset="-8"/>
    </g>
    <g class="r-body">
      <path d="M72 150V112h76v38z" fill="#9AA7B8"/>
      <g class="r-head">
        <path d="M62 68C50 46 54 32 62 30c10-2 22 8 28 18z" fill="#9AA7B8"/><path d="M158 68c12-22 8-36 0-38-10-2-22 8-28 18z" fill="#9AA7B8"/>
        <path d="M67 55c-4-8-4-13-1-14 4 0 8 4 11 8zM153 55c4-8 4-13 1-14-4 0-8 4-11 8z" fill="#F894BF" stroke="none"/>
        <path d="M110 40c32 0 50 18 54 40l12 12-14 3c-6 18-26 29-52 29s-46-11-52-29l-14-3 12-12c4-22 22-40 54-40z" fill="#9AA7B8"/>
        <path d="M110 66c-14-10-36-8-45 10 10 0 24-2 34 8h22c10-10 24-8 34-8-9-18-31-20-45-10z" fill="#fff" stroke="none"/>
        <path d="M99 79c-12-9-32-4-41 14 10 14 34 14 43 0zM121 79c12-9 32-4 41 14-10 14-34 14-43 0z" fill="#4B5466" stroke="none"/>
        <path d="M110 84c-13 0-23 10-23 21s10 17 23 17 23-6 23-17-10-21-23-21z" fill="#fff" stroke="none"/>
        <g class="r-eyes" stroke="none"><circle cx="83" cy="88" r="9" fill="#fff"/><circle cx="137" cy="88" r="9" fill="#fff"/>
          <g class="r-pupils" fill="${INK}"><circle cx="84" cy="88" r="5.500"/><circle cx="136" cy="88" r="5.500"/></g>
          <circle cx="82" cy="85.500" r="2" fill="#fff"/><circle cx="134" cy="85.500" r="2" fill="#fff"/></g>
        <path class="r-eyes-happy" d="M75 91c3-8 13-8 16 0M129 91c3-8 13-8 16 0" stroke="#fff"/>
        <path class="r-eyes-shut" d="M75 88c3 6 13 6 16 0M129 88c3 6 13 6 16 0" stroke="#fff"/>
        <path d="M102 93c0-4 16-4 16 0s-5 8-8 8-8-4-8-8z" fill="${INK}" stroke="none"/>
        <path class="r-mouth" d="M101 107c3 4 7 4 9 0 2 4 6 4 9 0" stroke-width="4"/>
        <path class="r-mouth-open" d="M100 106h20c0 7-4 12-10 12s-10-5-10-12z" fill="#F4622E" stroke-width="4"/>
        <g class="r-hat">
          <path d="M97 23c0-14 26-14 26 0" stroke-width="7"/>
          <path d="M66 46c2-16 20-25 44-25s42 9 44 25z" fill="#2CC7B4"/><path d="M84 37c4-5 9-7 16-8" stroke="#fff"/>
          <rect x="58" y="42" width="104" height="13" rx="6.500" fill="#159C8D"/>
        </g>
      </g>
    </g>
    <path d="M58 144h104l-9 66c-1 6-4 9-10 9H77c-6 0-9-3-10-9z" fill="#2CC7B4"/>
    <path d="M86 162l4 40M110 162v40M134 162l-4 40" stroke="#0F7F73"/>
    <rect x="49" y="134" width="122" height="18" rx="9" fill="#159C8D"/>
    <g class="r-paw-r"><path d="M130 142c-4-14 20-14 18 0 0 8-18 8-18 0z" fill="#4B5466"/></g>
    <g class="r-paw-l"><path d="M72 142c-4-14 20-14 18 0 0 8-18 8-18 0z" fill="#4B5466"/></g>
    <g class="r-glass">
      <path d="m56 116 22 26" stroke-width="14"/><path d="m58 118 19 23" stroke="#F4622E" stroke-width="6"/>
      <circle cx="40" cy="96" r="25" fill="#DFF2FF" fill-opacity=".85" stroke-width="6"/><path d="M27 92c2-6 6-10 13-11" stroke="#fff"/>
      <path d="M68 140c-4-14 20-14 18 0 0 8-18 8-18 0z" fill="#4B5466"/>
    </g>
    <g class="r-zzz"><path d="M170 60h14l-14 16h14"/><path d="M188 28h18l-18 20h18"/></g>
  </svg>`;
}

// Stacks of drives behind the belt: the inside of a PC as a skyline.
const SKYLINE = `
  <svg class="skyline" viewBox="0 0 600 150" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
    <g class="sky-back"><rect x="8" y="78" width="74" height="80" rx="8"/><rect x="150" y="96" width="96" height="60" rx="8"/><rect x="288" y="54" width="66" height="100" rx="8"/><rect x="430" y="30" width="88" height="124" rx="8"/><rect x="540" y="70" width="80" height="90" rx="8"/></g>
    <g class="sky-front"><rect x="70" y="104" width="92" height="50" rx="8"/><rect x="236" y="88" width="72" height="70" rx="8"/><rect x="346" y="100" width="100" height="56" rx="8"/><rect x="500" y="92" width="62" height="66" rx="8"/></g>
    <g class="sky-lights"><rect x="84" y="116" width="26" height="6" rx="3"/><circle cx="146" cy="119" r="4"/><rect x="250" y="102" width="20" height="6" rx="3"/><circle cx="292" cy="105" r="4"/><rect x="362" y="114" width="30" height="6" rx="3"/><circle cx="428" cy="117" r="4"/><rect x="446" y="46" width="24" height="6" rx="3"/><circle cx="502" cy="49" r="4"/><circle cx="66" cy="93" r="4"/><circle cx="338" cy="69" r="4"/></g>
  </svg>`;
