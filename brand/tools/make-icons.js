'use strict';
// Rasterises the brand SVGs to PNG and assembles the Windows icon.   npx --yes electron@44 brand/tools/make-icons.js
// Runs build-svg.js first, then writes:
//   ui/assets/icon.ico        multi-size Windows icon (16, 24, 32, 48, 64, 128, 256), PNG-compressed entries
//   brand/png/app-icon-*.png   app icon at 16 ... 1024 px
//   brand/png/mark-*.png, lockup-horizontal-*.png   marks and lockups for documents
// Electron is used only as a convenient SVG rasteriser; nothing here ships in the app.
const { app, BrowserWindow } = require('electron');
const fs = require('node:fs');
const path = require('node:path');
const { appIconSvg, appIconPxSvg, PX_ICONS, build } = require('./build-svg');

const root = path.join(__dirname, '..', '..');
app.disableHardwareAcceleration();

// 16 to 48 px use the pixel-grid drawings (PX_ICONS in build-svg.js); 64 px and up scale the master app icon.
const ICON_SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024];
const iconSvg = size => (PX_ICONS[size] ? appIconPxSvg(size) : appIconSvg());
const ICO_SIZES = [16, 24, 32, 48, 64, 128, 256];

function buildIco(entries) {
  const head = Buffer.alloc(6 + 16 * entries.length);
  head.writeUInt16LE(0, 0); head.writeUInt16LE(1, 2); head.writeUInt16LE(entries.length, 4);
  let offset = head.length;
  entries.forEach(({ size, png }, i) => {
    const o = 6 + 16 * i;
    head[o] = size >= 256 ? 0 : size; head[o + 1] = size >= 256 ? 0 : size; head[o + 2] = 0; head[o + 3] = 0;
    head.writeUInt16LE(1, o + 4); head.writeUInt16LE(32, o + 6);
    head.writeUInt32LE(png.length, o + 8); head.writeUInt32LE(offset, o + 12);
    offset += png.length;
  });
  return Buffer.concat([head, ...entries.map(e => e.png)]);
}

app.whenReady().then(async () => {
  try {
    build();

    // One window for the whole run: destroying a window makes later loadURL calls fail in Electron.
    const win = new BrowserWindow({ show: false, width: 300, height: 300, webPreferences: { offscreen: true } });
    await win.loadURL('data:text/html,<html><body></body></html>');
    const raster = async (svg, w, h = w) => {
      const prepared = svg.replace(/<svg\b([^>]*)>/, (m, a) => '<svg' + a.replace(/\s(width|height)="[^"]*"/g, '') + ` width="${w}" height="${h}">`);
      const url = await win.webContents.executeJavaScript(`(async()=>{
        const img=new Image(); img.src='data:image/svg+xml;base64,'+btoa(unescape(encodeURIComponent(${JSON.stringify(prepared)}))); await img.decode();
        const c=document.createElement('canvas'); c.width=${w}; c.height=${h}; c.getContext('2d').drawImage(img,0,0,${w},${h}); return c.toDataURL('image/png');})()`);
      return Buffer.from(url.split(',')[1], 'base64');
    };

    const pngDir = path.join(root, 'brand', 'png');
    fs.mkdirSync(pngDir, { recursive: true });
    const icons = {};
    for (const size of ICON_SIZES) {
      icons[size] = await raster(iconSvg(size), size);
      fs.writeFileSync(path.join(pngDir, `app-icon-${size}.png`), icons[size]);
    }
    fs.writeFileSync(path.join(root, 'ui', 'assets', 'icon.ico'), buildIco(ICO_SIZES.map(size => ({ size, png: icons[size] }))));

    const svgDir = path.join(root, 'brand', 'svg');
    for (const v of ['dark', 'light']) {
      fs.writeFileSync(path.join(pngDir, `mark-${v}-512.png`), await raster(fs.readFileSync(path.join(svgDir, `mark-${v}.svg`), 'utf8'), 512));
      const lockup = fs.readFileSync(path.join(svgDir, `lockup-horizontal-${v}.svg`), 'utf8');
      const [, w, h] = lockup.match(/viewBox="0 0 (\d+) (\d+)"/);
      fs.writeFileSync(path.join(pngDir, `lockup-horizontal-${v}.png`), await raster(lockup, w * 2, h * 2));
    }
    console.log('Icon set written: ui/assets/icon.ico and brand/png');
  } catch (e) { console.error(e); process.exitCode = 1; }
  app.quit();
});
