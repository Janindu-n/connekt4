# Connekt4 UI Design Specification & OpenPencil Audit

## 1. Visual Direction & Color System
Connekt4 is styled as a warm, sunlit tabletop studio object resting on alabaster paper (`#F6F3EC`) — supporting both **Connect 4** (tactile molded cobalt plastic with recessed Crimson Red and Sunburst Yellow pucks) and **Othello** (deep forest-walnut bezel with emerald baize interior and double-sided Obsidian Black / Ivory White discs).

| Token | Hex / Value | Role |
|---|---|---|
| `--bg-alabaster` | `#F6F3EC` | Primary tabletop studio background |
| `--bg-highlight` | `#FFFDF9` | Top radial surface highlight & card surface (`--surface-card`) |
| `--bg-edge` | `#EAE3D5` | Outer radial tabletop vignette |
| `--surface-muted` | `#F2EDE2` | Secondary buttons, code pill, greeting badge |
| `--ink` | `#182033` | Primary typography, headings, & Othello Seat 1 score numeral |
| `--slate` | `#5B6478` | Secondary labels, hints, & Othello Seat 2 score numeral |
| `--cobalt` | `#1B4FD8` | Connect 4 primary CTA fill & board front plate (`#255BE6` -> `#1B4FD8` -> `#1239A6`) |
| `--cobalt-dark` | `#1239A6` | Connect 4 board depth shadow, feet, 3D button lip |
| `--cobalt-deep` | `#0B2266` | Connect 4 recessed board interior & foot base |
| `--emerald` | `#157347` | Othello primary CTA fill, lobby picker ring, & active turn banner (`5.96:1` contrast with `#FFFFFF`) |
| `--emerald-bright` | `#1C8C58` | Othello CTA top bevel gradient |
| `--emerald-dark` | `#0E5232` | Othello CTA 3D lip & waiting eyebrow accent |
| `--emerald-deep` | `#082416` | Deep walnut-forest Othello frame shadow (`#0E3A24` -> `#082416`) |
| `--emerald-baize` | `#166C41` | Tactile Othello baize playing field (`#1B7F4D` highlight -> `#166C41` -> `#115734`) |
| `--red` / `--red-dark` / `--red-ink` | `#E53935` / `#B71C1C` / `#A71D1A` | Crimson Red puck gradient & high-contrast red score text |
| `--yellow` / `--yellow-dark` / `--yellow-ink` | `#F5B800` / `#C48B00` / `#8C6200` | Sunburst Yellow puck gradient & high-contrast yellow score text |
| Othello Black Disc | `#141821` (`#343C4F` -> `#1C222E` -> `#0B0E14`) | Obsidian Black face (`face-black`, `rotateY(0deg)`), `#1C222E` count badge |
| Othello White Disc | `#F4F1E8` (`#FFFFFF` -> `#F6F3EA` -> `#D8D3C8`) | Warm Ivory face (`face-white`, `rotateY(180deg)`), `#F4F1E8` count badge |
| Placeholder Slate | `#6B7385` | `.code-input::placeholder` muted hint passing WCAG AA (`>= 4.5:1` on `#FFFFFF`) |
| Win Highlight Ring | `#FFF8D6` / `#A7F3D0` | Connect 4 glowing ring on `winning_cells` / Othello soft emerald rim on winner discs |

## 2. Typography & Spacing Scale
- **UI Sans**: `"Plus Jakarta Sans"` (weights `500`, `700`, `800`), loaded non-blocking with `media="print" onload="this.media='all'"` and system fallback `-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif`.
- **Monospace**: `"JetBrains Mono"` (`700`) for 6-character room codes (`font-variant-numeric: tabular-nums` on scoreboard numerals and Othello live disc counts).
- **Spacing & Radii**: 4px baseline (`4px`, `8px`, `12px`, `16px`, `20px`, `24px`, `28px`), button/input/baize radius `12px`, inner cards/boards/picker tiles `16px`, studio cards `24px`, pills/badges `999px` (`.othello-cell` explicitly `0`).

## 3. Views & Layout Budget
1. **Name View (`#view-name`)**: Mini-board mark, single `<h1>Connekt4</h1>`, `"Connect 4 & Othello · Two-player tabletop"` subtitle, optional `#pending-join-pill` (`?join=CODE`), `#name-input` (16 chars max), `#btn-name-submit`.
2. **Lobby View (`#view-lobby`)**: Greeting pill + `#btn-edit-name` (`44x44px` tap target), `#game-picker` (`role="radiogroup"` with `#pick-connect4` `"7×6 Drop"` and `#pick-othello` `"8×8 Flip"` persisted in `localStorage.connekt4_selected_game`), dynamic `#btn-create-game` (`"Create Connect 4 Game"` in Royal Cobalt / `"Create Othello Game"` in Forest Emerald), `#join-code-input` (6-char uppercase monospace), `#btn-join-game`, inline `#lobby-error`.
3. **Game View (`#view-game[data-game="connect4" | "othello"]`)**: Locked inside `100dvh` (`overflow: hidden`) with `env(safe-area-inset-*)`:
   - **Header**: `#player-red` (with `#red-disc-count` badge in Othello), scoreboard (`#score-red` : `#score-yellow` tracking session round wins + `#room-code-chip` with `#conn-dot` and 44px expanded touch area), `#player-yellow` (with `#yellow-disc-count` badge in Othello), `#btn-exit-top` (`44x44px`).
   - **Turn Banner (`#turn-banner`)**: Single-line live state pill (Cobalt for Connect 4 turn, Forest Emerald for Othello turn; forced-pass announcements and final disc-count summary on Othello game over).
   - **Connect 4 Stage (`#board-stage`, `data-game="connect4"`)**: `--board-w: min(94vw, 460px, calc((100dvh - 250px) * 7 / 6))` ensures `#preview-rail`, `#board-frame` (`7:6` SVG `viewBox="0 0 700 600"` `evenodd` 42-hole cutout mask layered above `#pucks-layer`), `.board-feet`, and `#gameover-bar` fit cleanly inside `390x844` mobile and `1280x800` desktop with zero scroll.
   - **Othello Stage (`#othello-board-frame`, `data-game="othello"`)**: `--othello-w: min(94vw, 430px, calc(100dvh - 216px))` renders an `8×8` emerald baize grid (`#othello-grid`) with 4 star points (`25%` / `75%` intersections) and fits cleanly inside `100dvh` even with `#gameover-bar` visible:
     - **`390x844` Mobile**: `scrollH = clientH = 844`, board `366.59×366.59px` (`43.81×43.81px` cells), `boardBottom = 618.3px`, `gameoverTop = 768px`, `gameoverBottom = 832px` (zero scroll, zero overlap).
     - **`1280x800` Desktop**: `scrollH = clientH = 800`, board `430×430px` (`51.75×51.75px` cells), `boardBottom = 626px`, `gameoverTop = 718px`, `gameoverBottom = 788px` (zero scroll, zero overlap).
   - **Overlays**: `#waiting-card` (`"Connect 4 · Waiting for partner"` / `"Othello · Waiting for partner"`, shown only while `status === "waiting"`) and `#closed-modal` (shown on `status === "closed"` or `4000` tab replacement).

## 4. Physics, Flip Transitions & Input Model
- **Connect 4 Gravity Drop (`animateDrop`)**: `requestAnimationFrame` sub-stepped Newtonian integration (`y += vy * dt`, `vy += g * dt`) starting at `-0.96 * cellSize` with `e = 0.26` restitution and 2 damped bounces (`~260ms` row 0 to `~450ms` row 5) using GPU `translate3d`, settling via CSS `--row` custom property.
- **Othello 3D Overturning (`reconcileOthelloBoard` / `attemptPlace`)**:
  - `.othello-cell` establishes `perspective: 420px`; `.othello-disc` uses `transform-style: preserve-3d` with back-to-back `.face-black` (`rotateY(0deg)`) and `.face-white` (`rotateY(180deg)`), `backface-visibility: hidden`, and `transition: transform 340ms cubic-bezier(0.22, 0.9, 0.3, 1)`.
  - Toggling `.is-black` / `.is-white` automatically overturns the physical 3D disc; `last_flipped` (and optimistic `computeOthelloFlips`) applies Chebyshev-ordered stagger `transition-delay: min(idx * 45ms, 220ms)` for an outward domino ripple.
  - Newly placed discs play a `150ms` scale pop-in (`othelloPlaceBlack` / `othelloPlaceWhite`) with a `.is-last` center pip on the visible face.
  - On `won` / `draw`, `#gameover-bar` waits until the 3D flip finishes (`>= 380ms`, skipped under `prefers-reduced-motion: reduce`).
- **Optimistic Reconciliation & Keyboard Support**: Moves lock input (`pendingMove`), animate on frame 0, send `drop` / `place` with `expected_move_count`, reconcile without restarting running transitions, and roll back cleanly on error/disconnect. Othello supports Arrow-key focus traversal across legal cells (`Enter`/`Space` placement).

## 5. OpenPencil CLI Design Audit (`@open-pencil/cli` v0.18.0)

### Commands Executed
```bash
npx -y @open-pencil/cli import web/index.html --css web/styles.css -o design/connekt4.fig --json
npx -y @open-pencil/cli lint design/connekt4.fig --preset strict
npx -y @open-pencil/cli analyze colors design/connekt4.fig
npx -y @open-pencil/cli analyze typography design/connekt4.fig
# Multi-view strict lint checks across #view-lobby (Connect 4 & Othello) and #view-game[data-game="othello"]
```

### Audit Findings & Fixes Applied
1. **Primary CTA & Gradient Fill Fallbacks (`0 errors`)**:
   - Solid `background-color` fallbacks alongside `background-image` gradients on `.btn-primary` (`#1B4FD8` -> `7.14:1`), `.btn-primary.is-emerald` / `[data-game="othello"] .btn-primary` (`#157347` -> `5.96:1`), `.swatch-red`, `.swatch-yellow`, `.othello-board-frame` (`#0E3A24`), and `.othello-baize` (`#166C41`) ensure accurate contrast evaluation.
2. **Lobby Placeholder Contrast (`Error -> Fixed`)**:
   - *Finding*: Multi-view strict lint flagged `error color-contrast` (`1.96:1`, `#B5B9C2` on `#FFFFFF`) on `.code-input::placeholder` (`rgba(91, 100, 120, 0.45)`) inside `#view-lobby`.
   - *Fix*: Updated `.code-input::placeholder` to `#6B7385` (`4.74:1` on `#FFFFFF`), bringing `#view-lobby` (both Connect 4 and Othello states) to **0 errors**.
3. **Othello Cell Radius & Touch Targets**:
   - *Finding*: Initial Othello view import flagged `64x` `consistent-radius` (`1px`) warnings on `.othello-cell` buttons.
   - *Fix*: Added explicit `border-radius: 0` on `.othello-cell` and kept picker cards `>= 64px` tall, header controls `44x44px`, `.btn-sm` `min-height: 44px`, and Othello cells `43.81×43.81px` on `390x844` mobile (`51.75×51.75px` on desktop), resulting in **0 errors** across all audited views:
     - `design/connekt4.fig` (Name View): `0 errors, 49 warnings`
     - Lobby Connect 4 view: `0 errors, 73 warnings`
     - Lobby Othello view: `0 errors, 73 warnings`
     - Game Othello view (`#view-game[data-game="othello"]` + `#gameover-bar`): `0 errors, 304 warnings`
4. **Remaining Non-Blocking Strict Warnings**:
   - `pixel-perfect` / `no-default-names` inside inline SVG icon vectors, `no-detached-instances`, `effect-style-required` (CSS `box-shadow` import mapping), `consistent-radius` on `999px` pill/circle tokens, and legacy `21px`/`17px`/`6px` paddings in shared button/input classes.
5. **Palette & Typography Summary**:
   - **Colors**: `10` unique in `design/connekt4.fig`; `18` across `#view-lobby` (`#157347`, `#082416`, `#F6F3EA`, `#D8D3C8`, `#141821`, `#EFF7F2`, `#6B7385`, etc.); `20` across `#view-game[data-game="othello"]` (`#071F13`, `#0B331F`, `#0E3A24`, `#166C41`, `#141821`, `#1C222E`, `#0B0E14`, `#F4F1E8`, `#157347`, etc.).
   - **Typography**: `Plus Jakarta Sans` (`28px ExtraBold`, `16px Medium/Regular`, `15px Bold`, `14px Bold/Medium`, `12px Regular`) and `JetBrains Mono` (`18px`/`12px` Bold).

