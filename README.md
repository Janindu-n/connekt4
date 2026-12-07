# Connekt4

Fast, lightweight two-player online **Connect 4** & **Othello (Reversi)** game suite built in **Rust** and packaged as a mobile-first **Progressive Web App (PWA)**.

Choose **Connect 4** or **Othello** on the home screen, create a 6-character room code, share it with your partner (they automatically join the right game), and play with real-time WebSocket sync, session head-to-head scoring, and instant Play Again / Exit flow.

## Games Included

- **Connect 4 (`7×6`)** — Classic Crimson Red vs. Sunburst Yellow pucks with real-life gravity + damped-bounce drop physics behind a perforated Royal Cobalt board mask, 4-axis winning combo highlights, and alternating round starters.
- **Othello / Reversi (`8×8`)** — Obsidian Black vs. Ivory White discs on a forest-emerald baize board with legal move indicators, **automatic 3D piece overturning** along all 8 directions, live disc counts, automatic forced-pass handling, and alternating round starters.

## Architecture

- **`crates/game-core`** — Pure-Rust, zero-clock/zero-OS-dependency engine and wire protocol:
  - [`board.rs`](crates/game-core/src/board.rs): Connect 4 `7×6` drop rules, 4-axis multi-line win detection, and win-before-draw check on the 42nd disc.
  - [`othello.rs`](crates/game-core/src/othello.rs): Othello `8×8` initial layout, 8-direction sandwich scanning, automatic flipping sorted by Chebyshev ripple distance, and legal-move calculation.
  - [`room.rs`](crates/game-core/src/room.rs): Unified `RoomState` machine with unambiguous 6-char room codes (`23456789ABCDEFGHJKLMNPQRSTUVWXYZ`), reconnect token reclamation, stale-move protection, forced-pass detection, and rematch starter alternation.
- **`crates/cf-worker`** — Primary production backend compiled to WebAssembly (`worker = "0.9"`) for **Cloudflare Workers Free Plan**:
  - Serves `web/` via **Workers Static Assets** (free, unlimited bandwidth).
  - Routes `/api/*` and `/ws/*` to SQLite-backed **Durable Objects** (`GameRoom`) using the **WebSocket Hibernation API** and edge-level `ping` → `pong` auto-response (zero DO wakeups for heartbeats, 24h TTL cleanup alarm).
- **`crates/local-server`** — Native Rust `axum` server implementing the exact same HTTP/WS contract and serving `web/` for local development or optional **OCI Always Free / Docker** self-hosting.
- **`web/`** — Zero-framework Vanilla HTML/CSS/JS PWA with game chooser, Connect 4 drop physics, Othello 3D flip animation, `localStorage` identity + `sessionStorage` resume, and automatic mobile wake/network reconnection.
- **`design/`** — OpenPencil `.fig` design file (`design/connekt4.fig`) and strict design audit specification (`design/ui-spec.md`).

## Hosting Summary

| Platform | Verdict | Why |
|---|---|---|
| **Cloudflare Workers + SQLite Durable Objects** | **Recommended (Free Plan)** | Free static assets, native Rust WASM, persistent per-room Durable Objects with WebSocket Hibernation, automatic HTTPS (`*.workers.dev`). |
| **Oracle Cloud (OCI Always Free) / Docker** | **Secondary Fallback** | Run `crates/local-server` natively via `Dockerfile` if you prefer a traditional always-on container/VM. |
| **Vercel** | **Not Recommended** | Serverless functions lack persistent native WebSockets without an external relay. |

## Deploy to Cloudflare Workers (Free Plan)

```bash
# 1. Prerequisites (one-time)
rustup target add wasm32-unknown-unknown
cargo install worker-build --locked

# 2. Authenticate and deploy
cd crates/cf-worker
npx wrangler login
npx wrangler deploy
```

Wrangler compiles `crates/cf-worker` via `worker-build --release`, provisions the `GameRoom` SQLite Durable Object migration, uploads `web/`, and prints your live HTTPS `*.workers.dev` URL.

## Install as a Phone PWA

Open your deployed HTTPS URL on mobile:
- **iOS Safari**: Tap **Share** → **Add to Home Screen**.
- **Android Chrome**: Tap **⋮ Menu** → **Install app** (or **Add to Home screen**).

## Local Development & Verification

```bash
# Run all Rust unit & integration tests (38 tests)
cargo test -p game-core -p local-server -p cf-worker

# Lint host and wasm32 targets
cargo clippy -p game-core -p local-server --all-targets -- -D warnings
cargo clippy -p cf-worker --target wasm32-unknown-unknown -- -D warnings

# Run local server (http://localhost:8787)
cargo run -p local-server

# Run automated 2-player Connect 4 + Othello WebSocket & PWA E2E check
node scripts/e2e_ws_test.mjs http://127.0.0.1:8787

# Regenerate anti-aliased PNG PWA icons (optional)
python3 scripts/generate_icons.py
```

## Optional Docker / OCI Self-Hosting

```bash
docker build -t connekt4 .
docker run -d -p 8787:8787 --name connekt4 connekt4
```

Place Caddy, Nginx, or Cloudflare Tunnel in front of port `8787` to provide HTTPS/WSS (required for PWA installation and Service Workers outside `localhost`).
