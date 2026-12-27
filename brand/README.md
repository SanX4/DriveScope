# DriveScope: logo kit

**Mark: "Disc map".** A drive disc cut into four folder blocks that turn around an open centre: the disc is the drive, the blocks are the folder map, the open square is the scope. One block is lit, the one you are looking at.

See `preview/kit-board.png` for everything on one sheet.

![The logo kit: horizontal and stacked logos on dark and light, the app icon from 256 to 16 px, and the four colours](preview/kit-board.png)

## Files

| Folder | Contents |
|---|---|
| `svg/` | Masters (all shapes, no live text): `symbol` and its small cut, `wordmark`, `horizontal`, `stacked` and `app-icon`, which has its own drawings at 16, 24, 32 and 48 px. |
| `png/` | The same at fixed sizes with clear backgrounds. The app icon from 16 to 1024 px. |
| `ico/` | `drivescope.ico` (16 to 256 px) for the Windows programs. |
| `web/` | `favicon.ico`, `favicon.svg`, touch and manifest icons, `site.webmanifest`, `head-snippet.html`. |
| `github/` | `social-preview.png` (1280 x 640), the picture shown when the repository is linked. |
| `source/` | The scripts that draw all of this and the programs' own icons. Change the numbers there, not the SVGs by hand. |

Each logo comes in four versions:

| Name ends in | Use |
|---|---|
| `on-dark` | The main logo, on dark backgrounds |
| `on-light` | The main logo, on light backgrounds |
| `white`, `black` | One colour, for print, stamps and engraving |

## Colour

| Name | HEX | RGB | Use |
|---|---|---|---|
| Steel | `#A9C9FF` | 169 201 255 | The lit block on dark backgrounds |
| Blue | `#4474DC` | 68 116 220 | The other blocks on dark backgrounds |
| Steel deep | `#2F5FB8` | 47 95 184 | The lit block on light backgrounds |
| Black | `#000000` | 0 0 0 | Blocks and text on light backgrounds, and the icon tile |
| Paper | `#F2F3F6` | 242 243 246 | Text on dark backgrounds |

The icon tile is black with a soft sheen from `#1D1F24` at its top-left corner. CMYK and Pantone values have not been chosen.

## Usage

- **Clear space:** keep empty space around the logo at least 1.5 times as wide as the open centre (about 1/4 of the symbol's width).
- **Small sizes:** under 24 px use the small cut (`symbol-small`) or the app icon drawn for that size. Minimum 16 px. The horizontal logo needs 28 px of height, the stacked one 48 px.
- **Which one:** the symbol for icons and square places, the horizontal logo for headers, the stacked logo for square spaces.
- **Don't:** turn, mirror, stretch or outline it, light a different block, close the open centre, change its colours, or put it on a busy picture.

## Construction

On a canvas of 256 units the disc is 236 across. Gaps of 14 units cut it around an open square of 40 units, and each corner is rounded with a radius of 9. The blocks are straight lines and arcs only; the numbers are in `source/geometry.js`.

## Drawing it again

```powershell
node brand/source/make-kit.js
```

It needs Node.js, and uses Microsoft Edge to turn the drawings into pictures.

## The name

"DriveScope" is set in Inter SemiBold with slightly tighter spacing and saved as shapes, by `source/wordmark.js`. Inter is by The Inter Project Authors, under the SIL Open Font License 1.1.

A trademark search has not been done. Run one (WIPO, EUIPO, USPTO, app stores and a reverse image search) before relying on the name or mark commercially.
