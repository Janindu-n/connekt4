# Connekt4 UI Design Specification & OpenPencil Audit

## 1. Visual Direction & Color System
Connekt4 is styled as a warm, sunlit tabletop studio object — tactile molded cobalt plastic with recessed Crimson Red and Sunburst Yellow pucks resting on warm alabaster paper.

| Token | Hex / Value | Role |
|---|---|---|
| `--bg-alabaster` | `#F6F3EC` | Primary tabletop studio background |
| `--bg-highlight` | `#FFFDF9` | Top radial surface highlight & card surface (`--surface-card`) |
| `--bg-edge` | `#EAE3D5` | Outer radial tabletop vignette |
| `--surface-muted` | `#F2EDE2` | Secondary buttons, code pill, greeting badge |
| `--ink` | `#182033` | Primary typography & headings |
| `--slate` | `#5B6478` | Secondary labels & hints |
| `--cobalt` | `#1B4FD8` | Primary CTA fill & board front plate (`#255BE6` -> `#1B4FD8` -> `#1239A6`) |
| `--cobalt-dark` | `#1239A6` | Board depth shadow, feet, 3D button lip |
| `--cobalt-deep` | `#0B2266` | Recessed board interior & foot base |
| `--red` / `--red-dark` / `--red-ink` | `#E53935` / `#B71C1C` / `#A71D1A` | Crimson Red puck gradient & high-contrast red score text |
| `--yellow` / `--yellow-dark` / `--yellow-ink` | `#F5B800` / `#C48B00` / `#8C6200` | Sunburst Yellow puck gradient & high-contrast yellow score text |
| Win Highlight Ring | `#FFF8D6` | Glowing warm-white ring on `winning_cells` |

## 2. Typography & Spacing Scale
- **UI Sans**: `"Plus Jakarta Sans"` (weights `500`, `700`, `800`), loaded non-blocking with `media="print" onload="this.media='all'"` and system fallback `-apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif`.
- **Monospace**: `"JetBrains Mono"` (`700`) for 6-character room codes (`font-variant-numeric: tabular-nums` on scoreboard numerals).
- **Spacing & Radii**: 4px baseline (`4px`, `8px`, `12px`, `16px`, `20px`, `24px`, `28px`), button/input radius `12px`, inner cards/board `16px`, studio cards `24px`, pills `999px`.

## 3. Views & Layout Budget
1. **Name View (`#view-name`)**: Mini-board mark, single `<h1>Connekt4</h1>`, optional `#pending-join-pill` (`?join=CODE`), `#name-input` (16 chars max), `#btn-name-submit`.
2. **Lobby View (`#view-lobby`)**: Greeting pill + `#btn-edit-name` (`44x44px` tap target), `#btn-create-game`, `#join-code-input` (6-char uppercase monospace), `#btn-join-game`, inline `#lobby-error`.
3. **Game View (`#view-game`)**: Locked inside `100dvh` (`overflow: hidden`) with `env(safe-area-inset-*)`:
   - **Header**: `#player-red`, scoreboard (`#score-red` : `#score-yellow` + `#room-code-chip` with `#conn-dot` and 44px expanded touch area), `#player-yellow`, `#btn-exit-top` (`44x44px`).
   - **Turn Banner (`#turn-banner`)**: Single-line live state pill.
   - **Board Stage (`#board-stage`)**: `--board-w: min(94vw, 460px, calc((100dvh - 250px) * 7 / 6))` ensures `#preview-rail`, `#board-frame` (`7:6` SVG `viewBox="0 0 700 600"` `evenodd` 42-hole cutout mask layered above `#pucks-layer`), `.board-feet`, and `#gameover-bar` fit cleanly inside both `390x844` mobile (`scrollH = clientH = 844`, `boardBottom = 611px`, `gameoverTop = 768px`, `gameoverBottom = 832px`) and `1280x800` desktop (`scrollH = clientH = 800`, `boardBottom = 633px`, `gameoverTop = 718px`, `gameoverBottom = 788px`) with zero scroll and zero board overlap.
   - **Overlays**: `#waiting-card` (shown only while `status === "waiting"`) and `#closed-modal` (shown on `status === "closed"` or `4000` tab replacement).

## 4. Physics & Input Model
- **Gravity Drop (`animateDrop`)**: `requestAnimationFrame` sub-stepped Newtonian integration (`y += vy * dt`, `vy += g * dt`) starting at `-0.96 * cellSize` with `e = 0.26` restitution and 2 damped bounces (`~260ms` row 0 to `~450ms` row 5) using GPU `translate3d`, settling via CSS `--row` custom property so board resizes stay aligned without re-layout. Respects `prefers-reduced-motion: reduce`.
- **Optimistic Reconciliation**: Drops lock input (`pendingMove`), animate on frame 0, send `{ type: "drop", col, expected_move_count }`, reconcile seamlessly on matching server `State`, and roll back cleanly on error or unexpected disconnect. End-of-game win rings (`#win-layer`), non-winning puck dimming (`opacity: 0.42`), and `#gameover-bar` wait until the final puck touches down.

## 5. OpenPencil CLI Design Audit (`@open-pencil/cli` v0.17.0)

### Commands Executed
```bash
npx -y @open-pencil/cli import web/index.html --css web/styles.css -o design/connekt4.fig --json
npx -y @open-pencil/cli lint design/connekt4.fig --preset strict
npx -y @open-pencil/cli analyze colors design/connekt4.fig
npx -y @open-pencil/cli analyze typography design/connekt4.fig
npx -y @open-pencil/cli analyze spacing design/connekt4.fig
```

### Audit Findings & Fixes Applied
1. **Primary CTA Color Contrast (Error -> Fixed)**:
   - *Initial finding*: `lint --preset strict` flagged `error color-contrast` (`1.02:1`) on `#btn-name-submit` (`"Continue"`). `@open-pencil/cli import` resolves solid `background-color` fills rather than CSS `linear-gradient(...)` inside `background:`.
   - *Fix*: Added explicit solid `background-color` fallbacks alongside `background-image: linear-gradient(...)` / `radial-gradient(...)` on `.btn-primary`, `.swatch-red`, `.swatch-yellow`, `.puck-disc`, `.board-backplate`, and `.board-foot`. After the fix, contrast passes at `7.14:1` (`#FFFFFF` on `#1B4FD8`), bringing `lint --preset strict` to **0 errors**.
2. **Multi-View Accessibility & Touch Targets (Checked across all 3 views)**:
   - Because `#view-lobby` and `#view-game` carry `[hidden]` by default in static HTML, `openpencil import` initially captures only the visible `#view-name` tree (`32` nodes in `design/connekt4.fig`). A supplemental `--cssText` audit revealing all three views (`172` nodes) surfaced `touch-target-size` warnings on `#btn-edit-name` (`28x28`), `#btn-exit-top` (`36x36`), `#btn-play-again` / `#btn-exit-game` (`40px` height), `#room-code-chip` (`74x22`), and `min-text-size` warnings (`11px` sublabels).
   - *Fix*: Raised `.btn-sm` and `.btn-link-muted` to `min-height: 44px`, `#btn-edit-name` and `#btn-exit-top` to `44x44px`, `.player-status` and `.room-chip` text to `12px`, and added an invisible `::after` `inset: -8px -4px` tap expansion on `.room-chip` so visual header compactness is preserved while meeting mobile tap-target ergonomics.
3. **Spacing & Radius Scale Alignment**:
   - *Initial finding*: `consistent-spacing` and `consistent-radius` flagged `14px` radii and `3px`/`5px`/`10px`/`14px`/`22px` gaps/paddings.
   - *Fix*: Standardized button/input radii to `12px`, card/tile radii to `16px`/`24px`, and gaps/paddings onto multiples of `4px`.
4. **Remaining Non-Blocking Strict Warnings in `design/connekt4.fig` (`0 errors, 42 warnings`)**:
   - `pixel-perfect` / `no-default-names` inside the inline 56x56 SVG (`brand-mark`) vector paths (`0.875x` viewBox scale from `64x64` and unnamed SVG `<circle>`/`<rect>` children), plus `<noscript>` import artifacts.
   - `no-detached-instances` (`field-group`) and `effect-style-required` (CSS `box-shadow` converted to per-node drop shadows during HTML import rather than Figma shared styles).
5. **Palette & Typography Summary (`design/connekt4.fig`)**:
   - **Colors (`10` unique in Name View; `18` across full multi-view check)**: `#182033` (7x), `#0D256E` (6x), `#E53935` (5x), `#F5B800` (5x), `#FFFAD6` (4x), `#1239A6` (2x), `#5B6478` (2x), `#FFFFFF` (2x), `#1B4FD8` (2x), `#FFFDF9` (1x).
   - **Typography (`6` styles)**: `Plus Jakarta Sans` at `28px ExtraBold`, `16px Regular`, `15px Bold`, `14px Bold`, `14px Medium`, and `12px Regular`.
