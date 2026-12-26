# DriveScope design

How DriveScope looks and why, for anyone adding a page or a window. Every value is in
`crates/drivescope-app/ui/theme.slint` and the controls are in `widgets.slint` beside it. Use those
rather than a colour or a size written in place.

## In short

- **Calm.** The map and the figures are the brightest things on the screen.
- **Rounded.** Panels, buttons and cards have soft corners. Nothing has a hard outline.
- **Few things at once.** One main button. Explanations wait behind a small "i".

## Colour

Each colour has a job.

| Job | Colour |
|---|---|
| Behind everything (`desk`) | `#16171B` |
| Panels (`island`) | `#1F2025` |
| Buttons on a panel (`raised`) | `#2A2C33` |
| Text (`text`) | `#ECEDF2` |
| Labels (`dim`) | `#B5B8C4` |
| Hints (`faint`) | `#9A9DAC` |
| Chosen, on, main button (`accent`) | `#8FA8FF` |
| Grew (`grew`) | `#EE8F88` |
| Freed (`freed`) | `#84CFA3` |
| Take care (`warn`) | `#E6C17C` |

- **The accent** is for what is chosen and for the main button. Blue is the default; violet, teal, sky
  and silver can be picked in Settings.
- **Red** is for growth and **green** for space that was freed. They are never the only sign: the words
  beside them say the same.
- **The map** gives each item one hue. Each ring further out is a step closer to the panel.
- Text has a contrast of at least 4.5 to 1 with what is behind it. The tests in `src/theme.rs` check it.
- In a Windows contrast theme only the system's colours are used, and shapes get edges.

## Type

Inter, built into the program: Regular for text, Medium and SemiBold for what matters more. Nothing is
smaller than 12 px at the normal size. Paths and commands are in Cascadia Mono.

## Shape and depth

- The window is a plain background with rounded panels on it, told apart by shade.
- Only what floats has a shadow: menus, windows and messages.
- Buttons are pills, 32 px high. Panels have 20 px corners, cards 14 px and rows 12 px.

## Movement

- Movement answers something the person did, eases out, and is over quickly: about 0.15 seconds for a
  control and half a second for a bar. The map takes a little longer, because its arcs travel.
- Nothing moves by itself except a scan in progress.
- When Windows asks for no movement, or **Less movement** is on, every change is immediate.

## Words

- Say what a thing is, then what to do. No scolding and no alarm: a full drive is not an error.
- Buttons say what happens: **Scan drive**, **Move to Recycle Bin**, **Open in Explorer**.
- A figure that is an estimate, partial or a lower limit says so.
