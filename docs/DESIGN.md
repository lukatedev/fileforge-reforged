# Design direction

Guide: Unslop by Damir Sokolovsky ([@heydamir](https://x.com/heydamir)), CC BY 4.0.

Reading this as: a desktop utility for people who want disk space back without surprises, in a plain ledger style, dial ENERGY 1 / RHYTHM 2 / MOTION 1.

- **Product.** Shows what takes up a disk and removes only what you confirm.
- **Character.** Exact, unhurried, plain.
- **World.** An inventory ledger: rows, figures that line up, nothing that shouts.
- **Moment.** The disk map, the only place with several colours. Each block is one folder.
- **Signature.** A thin share bar under each size, showing how much of the total it is.

## Decisions

| Choice | Reason |
|---|---|
| Graphite neutrals, one teal accent | People read long lists; colour is kept for the one action and the map |
| IBM Plex Sans, bundled | Has real tabular figures and reads well at 13-14 px; no remote loads |
| Top navigation, no sidebar, no cards | The content is wide lists; a rail would take width from paths |
| Rows with hairlines | A list of findings is a ledger, not a set of tiles |
| Small radius (6 px), no shadows except dialogs | Elevation only means "this is above the page" |
| No icons beyond none | Every control has a word; an icon set would add no information |
| Motion: only native focus and dialog | Nothing moves without being asked |
| Light, dark and system themes | The app is used in both; the person chooses |

## Screens

Summary, Clean, Space, Duplicates, Organize, Startup and programs, History, Settings.
Each long task shows: empty, working (with Cancel), stopped (partial results), unreadable items, error and done.
Nothing is changed without a dialog that lists what is deleted, what is quarantined, what needs an administrator and the space really freed.
