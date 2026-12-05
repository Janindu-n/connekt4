#!/usr/bin/env node
import assert from 'node:assert/strict';

const BASE_URL = (process.argv[2] || 'http://127.0.0.1:8787').replace(/\/+$/, '');
const WS_BASE = BASE_URL.replace(/^http/, 'ws');
const CODE_RE = /^[23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{6}$/;

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

class WsClient {
  constructor(url) {
    this.url = url;
    this.ws = new WebSocket(url);
    this.queue = [];
    this.waiters = [];
    this.closed = null;
    this.closeWaiters = [];

    this.ws.addEventListener('message', (ev) => {
      const item = ev.data;
      if (this.waiters.length > 0) {
        const resolve = this.waiters.shift();
        resolve(item);
      } else {
        this.queue.push(item);
      }
    });

    this.ws.addEventListener('close', (ev) => {
      this.closed = { code: ev.code, reason: ev.reason };
      while (this.closeWaiters.length > 0) {
        const resolve = this.closeWaiters.shift();
        resolve(this.closed);
      }
    });
  }

  async open(timeoutMs = 5000) {
    if (this.ws.readyState === WebSocket.OPEN) return;
    await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`WS open timeout: ${this.url}`)), timeoutMs);
      this.ws.addEventListener('open', () => {
        clearTimeout(timer);
        resolve();
      }, { once: true });
      this.ws.addEventListener('error', () => {
        clearTimeout(timer);
        reject(new Error(`WS error on open: ${this.url}`));
      }, { once: true });
    });
  }

  async nextRaw(timeoutMs = 5000) {
    if (this.queue.length > 0) return this.queue.shift();
    return await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('WS message timeout')), timeoutMs);
      this.waiters.push((val) => {
        clearTimeout(timer);
        resolve(val);
      });
    });
  }

  async nextJson(timeoutMs = 5000) {
    const raw = await this.nextRaw(timeoutMs);
    return JSON.parse(raw);
  }

  async nextState(predicate = null, timeoutMs = 5000) {
    const deadline = Date.now() + timeoutMs;
    while (true) {
      const rem = deadline - Date.now();
      if (rem <= 0) throw new Error('Timed out waiting for matching state');
      const msg = await this.nextJson(rem);
      if (msg.type === 'state' && (!predicate || predicate(msg.snapshot))) {
        return msg.snapshot;
      }
    }
  }

  async waitForClose(timeoutMs = 5000) {
    if (this.closed) return this.closed;
    return await new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error('WS close timeout')), timeoutMs);
      this.closeWaiters.push((info) => {
        clearTimeout(timer);
        resolve(info);
      });
    });
  }

  sendRaw(text) {
    this.ws.send(text);
  }

  sendJson(obj) {
    this.ws.send(JSON.stringify(obj));
  }

  close(code = 1000, reason = 'test done') {
    if (this.ws.readyState === WebSocket.OPEN || this.ws.readyState === WebSocket.CONNECTING) {
      this.ws.close(code, reason);
    }
  }
}

async function run() {
  console.log(`Testing Connekt4 server at ${BASE_URL}`);

  // 1. Health & PWA static assets
  const health = await fetch(`${BASE_URL}/api/health`);
  assert.equal(health.status, 200);
  assert.deepEqual(await health.json(), { ok: true });

  for (const [path, typePart] of [
    ['/', 'text/html'],
    ['/styles.css', 'text/css'],
    ['/app.js', 'javascript'],
    ['/manifest.webmanifest', ''],
    ['/sw.js', 'javascript'],
    ['/icons/icon-192.png', 'image/png'],
    ['/icons/icon-512.png', 'image/png'],
    ['/icons/apple-touch-icon.png', 'image/png'],
    ['/icons/icon-maskable-512.png', 'image/png'],
    ['/icons/favicon.svg', 'image/svg+xml'],
  ]) {
    const res = await fetch(`${BASE_URL}${path}`);
    assert.equal(res.status, 200, `Expected 200 for ${path}, got ${res.status}`);
    if (typePart) {
      const ct = res.headers.get('content-type') || '';
      assert(ct.includes(typePart), `Expected ${path} Content-Type to include ${typePart}, got ${ct}`);
    }
  }
  console.log('✓ Health check & all PWA assets returned 200');

  // 2. Nonexistent room lookup & WS 4004 error
  const missingResp = await fetch(`${BASE_URL}/api/rooms/222222`);
  assert.equal(missingResp.status, 404);
  assert.equal((await missingResp.json()).error, 'room_not_found');

  const missingWs = new WsClient(`${WS_BASE}/ws/222222?token=t_miss&name=Ghost`);
  await missingWs.open();
  const missErr = await missingWs.nextJson();
  assert.equal(missErr.type, 'error');
  assert.equal(missErr.code, 'room_not_found');
  const missClose = await missingWs.waitForClose();
  assert.equal(missClose.code, 4004);
  console.log('✓ Missing room rejected with HTTP 404 & WS 4004 room_not_found');

  // 3. Create room
  const createResp = await fetch(`${BASE_URL}/api/rooms`, { method: 'POST' });
  assert.equal(createResp.status, 201);
  const { code } = await createResp.json();
  assert(CODE_RE.test(code), `Unexpected room code: ${code}`);

  const lookupResp = await fetch(`${BASE_URL}/api/rooms/${code}`);
  assert.equal(lookupResp.status, 200);
  const lookup = await lookupResp.json();
  assert.equal(lookup.exists, true);
  assert.equal(lookup.joinable, true);
  assert.equal(lookup.status, 'waiting');
  console.log(`✓ Created room ${code}`);

  // 4. Player 1 (Red) & Player 2 (Yellow) join; 3rd player gets 4009 room_full
  const red = new WsClient(`${WS_BASE}/ws/${code}?token=tok_red&name=Alex`);
  await red.open();
  let rSnap = await red.nextState();
  assert.equal(rSnap.you, 'red');
  assert.equal(rSnap.status, 'waiting');

  const yellow = new WsClient(`${WS_BASE}/ws/${code}?token=tok_yellow&name=Sam`);
  await yellow.open();
  rSnap = await red.nextState((s) => s.status === 'playing');
  let ySnap = await yellow.nextState((s) => s.status === 'playing');
  assert.equal(ySnap.you, 'yellow');
  assert.equal(rSnap.turn, 'red');
  assert.equal(rSnap.round, 1);

  const third = new WsClient(`${WS_BASE}/ws/${code}?token=tok_third&name=Intruder`);
  await third.open();
  const thirdErr = await third.nextJson();
  assert.equal(thirdErr.type, 'error');
  assert.equal(thirdErr.code, 'room_full');
  const thirdClose = await third.waitForClose();
  assert.equal(thirdClose.code, 4009);
  console.log('✓ Two players joined; 3rd player rejected with 4009 room_full');

  // 5. Heartbeat ping -> pong
  red.sendRaw('ping');
  assert.equal(await red.nextRaw(), 'pong');
  yellow.sendRaw('ping');
  assert.equal(await yellow.nextRaw(), 'pong');
  console.log('✓ Heartbeat ping/pong verified');

  // 6. Out-of-turn and stale move validation
  yellow.sendJson({ type: 'drop', col: 0, expected_move_count: 0 });
  const turnErr = await yellow.nextJson();
  assert.equal(turnErr.type, 'error');
  assert.equal(turnErr.code, 'not_your_turn');
  await yellow.nextState(); // fresh state resend

  red.sendJson({ type: 'drop', col: 0, expected_move_count: 99 });
  const staleErr = await red.nextJson();
  assert.equal(staleErr.type, 'error');
  assert.equal(staleErr.code, 'stale_move');
  await red.nextState();
  console.log('✓ Out-of-turn & stale_move guards verified');

  // 7. Round 1: Red builds ascending diagonal (5,0), (4,1), (3,2), (2,3)
  // Sequence: R(0), Y(1), R(1), Y(2), R(3), Y(2), R(2), Y(3), R(4), Y(3), R(3)
  const r1Moves = [
    [red, 0],
    [yellow, 1],
    [red, 1],
    [yellow, 2],
    [red, 3],
    [yellow, 2],
    [red, 2],
    [yellow, 3],
    [red, 4],
    [yellow, 3],
    [red, 3],
  ];

  let moveCount = 0;
  for (const [player, col] of r1Moves) {
    player.sendJson({ type: 'drop', col, expected_move_count: moveCount });
    moveCount += 1;
    rSnap = await red.nextState((s) => s.move_count === moveCount);
    ySnap = await yellow.nextState((s) => s.move_count === moveCount);
  }

  assert.deepEqual(rSnap.status, { won: { winner: 'red' } });
  assert.deepEqual(rSnap.scores, { red: 1, yellow: 0, draws: 0 });
  assert.deepEqual(rSnap.winning_cells, [
    { row: 2, col: 3 },
    { row: 3, col: 2 },
    { row: 4, col: 1 },
    { row: 5, col: 0 },
  ]);
  assert.deepEqual(ySnap.winning_cells, rSnap.winning_cells);
  console.log('✓ Round 1 diagonal win + exact winning_cells + head-to-head score verified');

  // 8. Reconnect Red with same token -> reclaims Red seat and preserves scores
  red.close(1000, 'simulate mobile backgrounding');
  await red.waitForClose();
  ySnap = await yellow.nextState((s) => s.red && s.red.connected === false);
  assert.equal(ySnap.red.connected, false);

  const redReconnected = new WsClient(`${WS_BASE}/ws/${code}?token=tok_red&name=Alex`);
  await redReconnected.open();
  rSnap = await redReconnected.nextState((s) => s.red && s.red.connected === true);
  ySnap = await yellow.nextState((s) => s.red && s.red.connected === true);
  assert.equal(rSnap.you, 'red');
  assert.deepEqual(rSnap.scores, { red: 1, yellow: 0, draws: 0 });
  console.log('✓ Reconnect preserved Red seat, board, and head-to-head score');

  // 9. Play Again -> both ready -> Round 2 starts with Yellow moving first & colors preserved
  redReconnected.sendJson({ type: 'play_again' });
  rSnap = await redReconnected.nextState((s) => s.red && s.red.wants_rematch === true);
  ySnap = await yellow.nextState((s) => s.red && s.red.wants_rematch === true);
  assert.deepEqual(rSnap.status, { won: { winner: 'red' } });

  yellow.sendJson({ type: 'play_again' });
  rSnap = await redReconnected.nextState((s) => s.status === 'playing' && s.round === 2);
  ySnap = await yellow.nextState((s) => s.status === 'playing' && s.round === 2);
  assert.equal(rSnap.you, 'red');
  assert.equal(ySnap.you, 'yellow');
  assert.equal(rSnap.turn, 'yellow');
  assert.equal(rSnap.move_count, 0);
  assert.deepEqual(rSnap.scores, { red: 1, yellow: 0, draws: 0 });
  console.log('✓ Play Again reset board, kept colors, alternated starter to yellow (Round 2)');

  // 10. Round 2: Yellow vertical win in col 6
  const r2Moves = [
    [yellow, 6],
    [redReconnected, 0],
    [yellow, 6],
    [redReconnected, 0],
    [yellow, 6],
    [redReconnected, 0],
    [yellow, 6],
  ];
  moveCount = 0;
  for (const [player, col] of r2Moves) {
    player.sendJson({ type: 'drop', col, expected_move_count: moveCount });
    moveCount += 1;
    rSnap = await redReconnected.nextState((s) => s.move_count === moveCount);
    ySnap = await yellow.nextState((s) => s.move_count === moveCount);
  }
  assert.deepEqual(rSnap.status, { won: { winner: 'yellow' } });
  assert.deepEqual(rSnap.scores, { red: 1, yellow: 1, draws: 0 });
  assert.equal(rSnap.winning_cells.length, 4);
  console.log('✓ Round 2 vertical win verified (score 1 : 1)');

  // 11. Exit closes session & notifies partner
  redReconnected.sendJson({ type: 'exit' });
  ySnap = await yellow.nextState((s) => s.status === 'closed');
  assert.equal(ySnap.closed_by, 'Alex');

  const closedLookup = await fetch(`${BASE_URL}/api/rooms/${code}`);
  assert.equal(closedLookup.status, 200);
  const closedInfo = await closedLookup.json();
  assert.equal(closedInfo.joinable, false);
  assert.equal(closedInfo.status, 'closed');

  const closedJoin = new WsClient(`${WS_BASE}/ws/${code}?token=tok_red&name=Alex`);
  await closedJoin.open();
  const closedErr = await closedJoin.nextJson();
  assert.equal(closedErr.code, 'session_closed');
  assert.equal((await closedJoin.waitForClose()).code, 4010);

  redReconnected.close();
  yellow.close();
  await sleep(50);
  console.log('✓ Exit closed session, notified partner, and blocked further joins (4010)');
  console.log('\nALL E2E WEBSOCKET CHECKS PASSED');
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
