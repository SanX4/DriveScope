# DriveScope brand kit

The DriveScope mark is a drive disc cut into four folder blocks that pinwheel around an open centre: the disc is the drive, the blocks are the folder map, the open square is the scope. One block is lit, the one you are looking at.

## What is here

| Path | Contents |
| --- | --- |
| `svg/mark-{dark,light,black,white}.svg` | The mark alone (256 x 256). `dark` is for dark backgrounds, `light` for light ones, `black` and `white` are one-colour. |
| `svg/mark-small-*.svg` | Wide-gap cut of the mark for 16 to 24 px use outside the app icon. |
| `svg/wordmark-*.svg` | "DriveScope" as outlines. |
| `svg/lockup-horizontal-*.svg`, `svg/lockup-stacked-*.svg` | Mark and wordmark together. |
| `svg/app-icon.svg`, `svg/app-icon-{16,24,32,48}.svg` | The app icon: a rounded metallic-black tile with the mark. 16 to 48 px are drawn on their own pixel grid. |
| `png/` | App icon at 16 to 1024 px, mark at 512 px, horizontal lockups at 2x. |
| `brand-board.png` | One-page overview with mockups (rendered once; the scripts do not rebuild it). |
| `tools/` | Scripts that rebuild `svg/`, `png/` and the app's icon files. |

The files the app itself uses are `ui/assets/icon.ico` (copied to `src-tauri/icons/icon.ico` for the installer, executable and window) and `ui/assets/drivescope-mark.svg` (sidebar). Both are written by the scripts in `tools/`.

## Colour

| Role | Name | Hex | RGB |
| --- | --- | --- | --- |
| Tile (metallic black) | Black, with a sheen from `#1d1f24` at the top-left corner through `#000000` | `#000000` | 0, 0, 0 |
| Lit block on dark | Steel | `#a9c9ff` | 169, 201, 255 |
| Other blocks on dark | Blue | `#4474dc` | 68, 116, 220 |
| Lit block on light | Steel deep | `#2f5fb8` | 47, 95, 184 |
| Text on dark | Paper | `#f2f3f6` | 242, 243, 246 |
| Text and blocks on light | Black | `#000000` | 0, 0, 0 |

Steel is the app's own accent (`ui/style.css`). There is no grey in the mark. The tile is the only gradient in the kit and every stop is close to black. Contrast: steel on black 12.5:1, blue on black 4.8:1, steel deep on white 6.1:1, black on white 21:1. The kit is screen-only; no CMYK or Pantone values were set.

Use the **dark** variant on black or any dark surface, the **light** variant on white or light surfaces, and **black** or **white** when only one colour is available (print, stamps, favicons with a fixed colour). In the one-colour versions all four blocks share the colour; the gaps carry the idea.

## Construction

All values are on the 256-unit canvas. The disc is 236 across (centre 128, radius 118). The blocks are the disc cut by 14-unit gaps around a 40-unit open square (from 108 to 148), each corner rounded with radius 9. Each block is drawn with straight lines and circular arcs only. The geometry is in `tools/geometry.js`.

## Clear space and minimum size

- Clear space on every side: 1.5 x the open centre, 60 units, about a quarter of the mark's width.
- Mark alone: no smaller than 16 px. Below 24 px use `mark-small-*` or the pixel-grid app icons.
- Horizontal lockup: at least 28 px tall. Stacked lockup: at least 48 px tall.
- The app icon has hand-set drawings at 16, 24, 32 and 48 px (cuts on whole pixels). Larger sizes scale the master.

## Wordmark

Inter SemiBold, converted to outlines, tracking -18/1000 em. Inter is under the SIL Open Font License 1.1 (Copyright 2016 The Inter Project Authors), which allows this use. Do not retype the wordmark; use the SVGs. The outlines were extracted once by `tools/wordmark.js` into `tools/wordmark.json`.

## Do not

- Rotate, mirror or recolour blocks outside the palette, or light a different block.
- Close the open centre, change the gaps, or add shadows, gradients, outlines or glow.
- Stretch or skew, or place the dark variant on a light surface (or the reverse).
- Place the mark on busy imagery without a solid tile or panel behind it.

## Rebuild

```powershell
node brand/tools/build-svg.js
npx --yes electron@44 brand/tools/make-icons.js
```

`build-svg.js` writes `svg/` and `ui/assets/drivescope-mark.svg`; `make-icons.js` runs it, then writes `png/` and `ui/assets/icon.ico` (seven PNG-compressed sizes: 16, 24, 32, 48, 64, 128, 256). Electron is used only as an SVG rasteriser. `tools/wordmark.js` needs opentype.js, which is not a project dependency, and only needs re-running if the wordmark changes.

## Not done

No trademark or reverse-image search has been run on the mark. Open a search before using the name or mark commercially.
