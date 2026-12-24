# Design: mmbrowser

The locked system for the Linux window, its built-in pages and the Windows build. Change it on
purpose; the file is the rule. Made with the Hallmark skill (2026-12-22), kept brand.

## System
- Kind: app screen, genre modern-minimal, dark only
- Kept from the brand: copper `#d98e5f`, the MM logo, `system-ui`, 4px maximum radius, no gradients, no glass
- Signature: the awake/asleep bar on the new tab page, taken from the two bars under the MM logo.
  The same accent bar marks "on" in the toolbar and the current workspace

## Tokens
| Role | Value | Use |
|---|---|---|
| paper | `#1a1816` | the page: web area, built-in pages |
| frame (paper-2) | `#23201d` | toolbar, sidebar, menus, fields on a page |
| raised (paper-3) | `#312c28` | hover, current row |
| rule | `#3f3934` | hairlines under headings and between rows |
| edge | `#81776f` | borders of controls, 3:1 or more on all three surfaces |
| ink | `#ece8e4` | text |
| muted | `#a89f97` | secondary text, 4.5:1 or more on all three surfaces |
| accent | `#d98e5f` | state only: on, focus, checked, awake |

Sources: `crates/mmbrowser/assets/tokens.css` (HTML, both builds) and `assets/shell.css` (GTK, names
prefixed `mmb_`). A colour changes in both. The Windows toolbar and sidebar are
`crates/mmbrowser-win/assets/shell.html`.

## Rules
- Windows only: the toolbar is the title bar; the window buttons sit at its right end, 46px wide each.
- The frame is one step lighter than the page. That step separates them; there is no divider line.
- Only surfaces that float (menus, find bar) have both an edge and a shadow.
- A settings row is a label on the left and its control on the right (`panel::row`).
- Focus is a 2px accent ring on every control.
- Windows only: a tab and a site show the site's own icon, or its first letter on `rule`. Pins, and
  the grid "Your sites" on the new tab page, use the same mark. The memory figure stays the largest thing.
- The current tab carries the accent bar at its left edge.
- The main action on a bar that floats is filled with ink; the others are plain. The accent stays for state.
- Motion only shows a change (owner, 2026-12-23, was "No motion"): a new tab, the current tab, a bar or a
  page appearing 140 ms, hover 120 ms, and a turning mark while a tab loads. Only `transform`, `opacity`
  and hover colours move. None of it with Windows' animation effects off. The GTK window has none.
