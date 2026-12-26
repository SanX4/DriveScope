'use strict';
// Draws the whole DriveScope logo kit.   node brand/source/make-kit.js
// Runs build-svg.js, then writes png/, ico/, web/, github/social-preview.png and preview/kit-board.png, and copies the
// icon into the WebView2 edition (the native program takes it from ico/). Microsoft Edge, which is part of Windows, turns the drawings into pictures.
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { pathToFileURL } = require('node:url');
const { execFileSync } = require('node:child_process');
const { appIconSvg, appIconPxSvg, PX_ICONS, build } = require('./build-svg');

const root = path.join(__dirname, '..', '..'), brand = path.join(root, 'brand');
const edge = ['ProgramFiles(x86)', 'ProgramFiles'].map(v => path.join(process.env[v] || '', 'Microsoft/Edge/Application/msedge.exe')).find(p => fs.existsSync(p));
if (!edge) throw new Error('Microsoft Edge was not found');
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'drivescope-kit-'));
const run = (...args) => execFileSync(edge, ['--headless=new', '--disable-gpu', '--no-first-run', '--hide-scrollbars', '--force-device-scale-factor=1', `--user-data-dir=${path.join(temp, 'profile')}`, ...args], { encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'ignore'] });
const read = name => fs.readFileSync(path.join(brand, 'svg', `drivescope-${name}.svg`), 'utf8');
const write = (name, data) => { const p = path.join(brand, name); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, data); };

// 16 to 48 px use the pixel-grid drawings (PX_ICONS in build-svg.js); 64 px and up scale the master app icon.
const ICON_SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024], ICO_SIZES = [16, 24, 32, 48, 64, 128, 256];
const iconSvg = size => (PX_ICONS[size] ? appIconPxSvg(size) : appIconSvg());

// Every picture is drawn on a canvas in one page, which hands them back as text.
function rasterise(jobs) {
  const list = jobs.map(({ svg, w, h = w }) => ({ w, h, svg: 'data:image/svg+xml;base64,' + Buffer.from(svg.replace(/<svg\b([^>]*)>/, (m, a) => '<svg' + a.replace(/\s(width|height)="[^"]*"/g, '') + ` width="${w}" height="${h}">`)).toString('base64') }));
  const page = path.join(temp, 'raster.html');
  fs.writeFileSync(page, `<body><script>const jobs=${JSON.stringify(list)};onload=()=>{};(async()=>{const out=[];for(const j of jobs){const i=new Image();i.src=j.svg;await i.decode();const c=document.createElement('canvas');c.width=j.w;c.height=j.h;c.getContext('2d').drawImage(i,0,0,j.w,j.h);out.push(c.toDataURL('image/png').split(',')[1])}document.body.innerHTML='<pre>'+out.join(' ')+'</pre>'})()</script>`);
  const found = run('--virtual-time-budget=20000', '--dump-dom', pathToFileURL(page).href).match(/<pre>([^<]*)<\/pre>/);
  if (!found) throw new Error('Edge returned no pictures');
  return found[1].split(' ').map(t => Buffer.from(t, 'base64'));
}
function photograph(html, w, h, name) {
  const page = path.join(temp, 'page.html'), shot = path.join(temp, 'shot.png');
  fs.writeFileSync(page, html);
  run(`--window-size=${w},${h}`, `--screenshot=${shot}`, pathToFileURL(page).href);
  write(name, fs.readFileSync(shot));
}
function buildIco(entries) {
  const head = Buffer.alloc(6 + 16 * entries.length);
  head.writeUInt16LE(1, 2); head.writeUInt16LE(entries.length, 4);
  let offset = head.length;
  entries.forEach(({ size, png }, i) => {
    const o = 6 + 16 * i;
    head[o] = head[o + 1] = size >= 256 ? 0 : size;
    head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6);
    head.writeUInt32LE(png.length, o + 8); head.writeUInt32LE(offset, o + 12);
    offset += png.length;
  });
  return Buffer.concat([head, ...entries.map(e => e.png)]);
}

try {
  build();
  const jobs = ICON_SIZES.map(size => ({ name: `app-icon-${size}`, svg: iconSvg(size), w: size }));
  for (const v of ['on-dark', 'on-light', 'black', 'white']) {
    jobs.push({ name: `symbol-${v}-512`, svg: read(`symbol-${v}`), w: 512 });
    for (const kind of ['horizontal', 'stacked']) {
      const svg = read(`${kind}-${v}`), [, w, h] = svg.match(/viewBox="0 0 (\d+) (\d+)"/).map(Number);
      jobs.push({ name: `${kind}-${v}`, svg, w: w * 2, h: h * 2 });
    }
  }
  const web = [180, 192].map(size => ({ size, svg: appIconSvg(), w: size }));
  const pictures = rasterise([...jobs, ...web]), icons = {};
  jobs.forEach((j, i) => { write(`png/drivescope-${j.name}.png`, pictures[i]); if (j.name.startsWith('app-icon')) icons[j.w] = pictures[i]; });

  const ico = buildIco(ICO_SIZES.map(size => ({ size, png: icons[size] })));
  write('ico/drivescope.ico', ico);
  fs.writeFileSync(path.join(root, 'crates/drivescope-tauri/icons/icon.ico'), ico);

  write('web/favicon.ico', buildIco([16, 32, 48].map(size => ({ size, png: icons[size] }))));
  write('web/favicon.svg', read('app-icon'));
  write('web/apple-touch-icon.png', pictures[jobs.length]);
  write('web/icon-192.png', pictures[jobs.length + 1]);
  write('web/icon-512.png', icons[512]);
  const icon = size => ({ src: `icon-${size}.png`, sizes: `${size}x${size}`, type: 'image/png' });
  write('web/site.webmanifest', JSON.stringify({ name: 'DriveScope', short_name: 'DriveScope', icons: [icon(192), icon(512)], theme_color: '#16171b', background_color: '#16171b' }, null, 2) + '\n');
  write('web/head-snippet.html', ['<link rel="icon" href="/favicon.ico" sizes="any">', '<link rel="icon" href="/favicon.svg" type="image/svg+xml">', '<link rel="apple-touch-icon" href="/apple-touch-icon.png">', '<link rel="manifest" href="/site.webmanifest">', '<meta name="theme-color" content="#16171b">', ''].join('\n'));

  const font = weight => pathToFileURL(path.join(root, `crates/drivescope-app/ui/fonts/Inter-${weight}.ttf`)).href;
  const page = fill => name => fs.readFileSync(path.join(__dirname, name), 'utf8').replace(/\{\{(\w+):([\w.-]+)\}\}/g, (m, kind, v) => fill[kind](v));
  const filled = page({ svg: v => 'data:image/svg+xml;base64,' + Buffer.from(read(v)).toString('base64'), icon: v => 'data:image/png;base64,' + icons[v].toString('base64'), font });
  photograph(filled('social-preview.html'), 1280, 640, 'github/social-preview.png');
  photograph(filled('kit-board.html'), 1400, 1330, 'preview/kit-board.png');
  console.log('Logo kit written to brand/');
} finally {
  fs.rmSync(temp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
}
