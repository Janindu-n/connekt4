(() => {
  'use strict';

  const ROWS = 6;
  const COLS = 7;
  const OTHELLO_SIZE = 8;
  const OTHELLO_DIRS = [
    [-1, -1],
    [-1, 0],
    [-1, 1],
    [0, -1],
    [0, 1],
    [1, -1],
    [1, 0],
    [1, 1],
  ];
  const CODE_ALPHABET = '23456789ABCDEFGHJKLMNPQRSTUVWXYZ';
  const CODE_REGEX = /^[23456789ABCDEFGHJKLMNPQRSTUVWXYZ]{6}$/;

  const TOKEN_KEY = 'player_token';
  const NAME_KEY = 'connekt4_name';
  const ROOM_KEY = 'connekt4_room';
  const GAME_KEY = 'connekt4_selected_game';

  const HEARTBEAT_INTERVAL_MS = 15000;
  const PONG_TIMEOUT_MS = 5000;
  const RECONNECT_DELAYS_MS = [300, 600, 1200, 2500, 5000];

  const $ = (id) => document.getElementById(id);

  const els = {
    viewName: $('view-name'),
    pendingJoinPill: $('pending-join-pill'),
    pendingJoinText: $('pending-join-text'),
    nameForm: $('name-form'),
    nameInput: $('name-input'),
    nameHint: $('name-hint'),
    btnNameSubmit: $('btn-name-submit'),

    viewLobby: $('view-lobby'),
    lobbyPlayerName: $('lobby-player-name'),
    btnEditName: $('btn-edit-name'),
    gamePicker: $('game-picker'),
    pickConnect4: $('pick-connect4'),
    pickOthello: $('pick-othello'),
    btnCreateGame: $('btn-create-game'),
    joinForm: $('join-form'),
    joinCodeInput: $('join-code-input'),
    btnJoinGame: $('btn-join-game'),
    lobbyError: $('lobby-error'),

    viewGame: $('view-game'),
    playerRed: $('player-red'),
    redName: $('red-name'),
    redDot: $('red-dot'),
    redTag: $('red-tag'),
    redDiscCount: $('red-disc-count'),
    playerYellow: $('player-yellow'),
    yellowName: $('yellow-name'),
    yellowDot: $('yellow-dot'),
    yellowTag: $('yellow-tag'),
    yellowDiscCount: $('yellow-disc-count'),
    scoreRed: $('score-red'),
    scoreYellow: $('score-yellow'),
    roomCodeChip: $('room-code-chip'),
    connDot: $('conn-dot'),
    roomCodeText: $('room-code-text'),
    btnExitTop: $('btn-exit-top'),
    turnBanner: $('turn-banner'),

    boardStage: $('board-stage'),
    previewRail: $('preview-rail'),
    previewPuck: $('preview-puck'),
    boardFrame: $('board-frame'),
    boardFeet: document.querySelector('#board-stage .board-feet'),
    pucksLayer: $('pucks-layer'),
    winLayer: $('win-layer'),
    columnsLayer: $('columns-layer'),
    colZones: Array.from(document.querySelectorAll('#columns-layer .col-zone')),

    othelloBoardFrame: $('othello-board-frame'),
    othelloGrid: $('othello-grid'),

    waitingCard: $('waiting-card'),
    waitingHeading: $('waiting-heading'),
    waitingCodeDisplay: $('waiting-code-display'),
    btnCopyCode: $('btn-copy-code'),
    btnShareLink: $('btn-share-link'),
    btnCancelWait: $('btn-cancel-wait'),

    gameoverBar: $('gameover-bar'),
    gameoverTitle: $('gameover-title'),
    rematchHint: $('rematch-hint'),
    btnPlayAgain: $('btn-play-again'),
    btnExitGame: $('btn-exit-game'),

    closedModal: $('closed-modal'),
    closedTitle: $('closed-title'),
    closedMessage: $('closed-message'),
    btnBackLobby: $('btn-back-lobby'),
  };

  const reducedMotionQuery = window.matchMedia
    ? window.matchMedia('(prefers-reduced-motion: reduce)')
    : null;

  const appState = {
    token: getOrCreateToken(),
    playerName: loadStoredName(),
    selectedGame: loadSelectedGame(),
    activeGame: 'connect4',
    pendingJoinCode: null,
    editingNameFromLobby: false,
    roomCode: null,
    snapshot: null,

    // Connect 4 board rendering & animation state
    renderedDiscs: createEmptyGrid(),
    puckElements: createEmptyGrid(),
    lastKnownRound: null,
    lastKnownMoveCount: null,
    pendingMove: null,
    activeDrop: null,
    deferredFinishRender: false,

    // Othello board rendering & flip animation state
    othelloCells: createEmptyOthelloGrid(),
    othelloRendered: createEmptyOthelloGrid(),
    othelloDiscEls: createEmptyOthelloGrid(),
    othelloFlipUntil: 0,
    othelloFinishTimer: null,

    // Interaction state
    previewCol: 3,
    isHoveringBoard: false,
    activeTouchPointerId: null,
    touchPreviewCol: null,

    // WebSocket lifecycle state
    ws: null,
    wsConnSeq: 0,
    wsStatus: 'closed', // 'connecting' | 'open' | 'reconnecting' | 'closed'
    intentionalLeave: false,
    terminalStop: false,
    reconnectAttempt: 0,
    reconnectTimer: null,
    heartbeatTimer: null,
    pongTimer: null,
    awaitingPong: false,
    lobbyBusy: false,
    copyResetTimer: null,
    shareResetTimer: null,
  };

  function createEmptyGrid() {
    return Array.from({ length: ROWS }, () => Array(COLS).fill(null));
  }

  function createEmptyOthelloGrid() {
    return Array.from({ length: OTHELLO_SIZE }, () => Array(OTHELLO_SIZE).fill(null));
  }

  function normalizeGameKind(raw) {
    return raw === 'othello' ? 'othello' : 'connect4';
  }

  function loadSelectedGame() {
    try {
      return normalizeGameKind(localStorage.getItem(GAME_KEY));
    } catch (_) {
      return 'connect4';
    }
  }

  function saveSelectedGame(game) {
    try {
      localStorage.setItem(GAME_KEY, normalizeGameKind(game));
    } catch (_) {
      // Ignore storage failures
    }
  }

  function getOrCreateToken() {
    try {
      const existing = localStorage.getItem(TOKEN_KEY);
      if (existing && existing.trim()) {
        return existing.trim();
      }
    } catch (_) {
      // Ignore storage failures
    }

    let token = '';
    if (window.crypto && typeof window.crypto.randomUUID === 'function') {
      token = window.crypto.randomUUID();
    } else if (window.crypto && typeof window.crypto.getRandomValues === 'function') {
      const bytes = new Uint8Array(16);
      window.crypto.getRandomValues(bytes);
      token = Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
    } else {
      for (let i = 0; i < 32; i += 1) {
        token += Math.floor(Math.random() * 16).toString(16);
      }
    }

    try {
      localStorage.setItem(TOKEN_KEY, token);
    } catch (_) {
      // Ignore storage failures
    }
    return token;
  }

  function loadStoredName() {
    try {
      const raw = localStorage.getItem(NAME_KEY);
      return raw ? sanitizeNameClient(raw) : '';
    } catch (_) {
      return '';
    }
  }

  function saveStoredName(name) {
    try {
      localStorage.setItem(NAME_KEY, name);
    } catch (_) {
      // Ignore storage failures
    }
  }

  function saveActiveRoom(code) {
    try {
      if (code) {
        sessionStorage.setItem(ROOM_KEY, code);
      } else {
        sessionStorage.removeItem(ROOM_KEY);
      }
    } catch (_) {
      // Ignore storage failures
    }
  }

  function loadActiveRoom() {
    try {
      const raw = sessionStorage.getItem(ROOM_KEY);
      return raw ? normalizeCode(raw) : null;
    } catch (_) {
      return null;
    }
  }

  function sanitizeNameClient(raw) {
    const collapsed = String(raw || '').trim().replace(/\s+/g, ' ');
    return Array.from(collapsed).slice(0, 16).join('').trim();
  }

  function normalizeCode(raw) {
    const cleaned = String(raw || '')
      .toUpperCase()
      .replace(/[\s-]+/g, '');
    if (cleaned.length !== 6) return null;
    for (let i = 0; i < cleaned.length; i += 1) {
      if (!CODE_ALPHABET.includes(cleaned[i])) return null;
    }
    return CODE_REGEX.test(cleaned) ? cleaned : null;
  }

  function syncLobbyGamePicker() {
    const selected = normalizeGameKind(appState.selectedGame);
    appState.selectedGame = selected;
    const isOthello = selected === 'othello';

    if (els.pickConnect4) {
      els.pickConnect4.classList.toggle('is-selected', !isOthello);
      els.pickConnect4.setAttribute('aria-checked', String(!isOthello));
    }
    if (els.pickOthello) {
      els.pickOthello.classList.toggle('is-selected', isOthello);
      els.pickOthello.setAttribute('aria-checked', String(isOthello));
    }
    if (els.btnCreateGame) {
      els.btnCreateGame.dataset.game = selected;
      els.btnCreateGame.classList.toggle('is-emerald', isOthello);
      els.btnCreateGame.textContent = isOthello
        ? 'Create Othello Game'
        : 'Create Connect 4 Game';
    }
  }

  function selectLobbyGame(gameKind, { focusCard = false } = {}) {
    const normalized = normalizeGameKind(gameKind);
    appState.selectedGame = normalized;
    saveSelectedGame(normalized);
    syncLobbyGamePicker();
    if (focusCard) {
      const target = normalized === 'othello' ? els.pickOthello : els.pickConnect4;
      if (target) target.focus();
    }
  }

  function syncGameModeUi(gameKind) {
    const normalized = normalizeGameKind(gameKind);
    const isOthello = normalized === 'othello';
    appState.activeGame = normalized;
    els.viewGame.dataset.game = normalized;

    els.previewRail.hidden = isOthello;
    els.boardFrame.hidden = isOthello;
    if (els.boardFeet) els.boardFeet.hidden = isOthello;
    els.othelloBoardFrame.hidden = !isOthello;

    els.redDiscCount.hidden = !isOthello;
    els.yellowDiscCount.hidden = !isOthello;
    els.waitingHeading.textContent = isOthello
      ? 'Othello · Waiting for partner'
      : 'Connect 4 · Waiting for partner';
  }

  function showView(viewName) {
    els.viewName.hidden = viewName !== 'name';
    els.viewLobby.hidden = viewName !== 'lobby';
    els.viewGame.hidden = viewName !== 'game';

    if (viewName === 'lobby') {
      els.lobbyPlayerName.textContent = appState.playerName || 'Player';
      syncLobbyGamePicker();
    }
  }

  function setLobbyError(message) {
    if (!message) {
      els.lobbyError.textContent = '';
      els.lobbyError.hidden = true;
      return;
    }
    els.lobbyError.textContent = message;
    els.lobbyError.hidden = false;
  }

  function setLobbyBusy(busy) {
    appState.lobbyBusy = busy;
    els.btnCreateGame.disabled = busy;
    els.btnJoinGame.disabled = busy;
    els.joinCodeInput.disabled = busy;
    if (els.pickConnect4) els.pickConnect4.disabled = busy;
    if (els.pickOthello) els.pickOthello.disabled = busy;
  }

  function updatePendingJoinBanner() {
    if (appState.pendingJoinCode) {
      els.pendingJoinText.textContent = `Joining room ${appState.pendingJoinCode}`;
      els.pendingJoinPill.hidden = false;
    } else {
      els.pendingJoinPill.hidden = true;
    }
  }

  function showNameView({ fromEdit = false } = {}) {
    appState.editingNameFromLobby = fromEdit;
    updatePendingJoinBanner();
    els.nameInput.value = appState.playerName || '';
    els.nameHint.textContent = 'Up to 16 characters, shown to your partner.';
    els.nameHint.classList.remove('is-error');
    showView('name');
    setTimeout(() => {
      els.nameInput.focus();
      els.nameInput.select();
    }, 30);
  }

  function showLobbyView(errorMessage = '') {
    cleanupConnectionAndBoard();
    appState.roomCode = null;
    appState.snapshot = null;
    saveActiveRoom(null);
    setLobbyBusy(false);
    setLobbyError(errorMessage);
    showView('lobby');
  }

  function formatWaitingCode(code) {
    return code || '------';
  }

  // =========================================================================
  // Gravity Drop Physics & Board Rendering
  // =========================================================================

  function createPuckElement(row, col, disc) {
    const wrapper = document.createElement('div');
    wrapper.className = 'puck';
    wrapper.style.setProperty('--col', String(col));
    wrapper.style.setProperty('--row', String(row));

    const inner = document.createElement('div');
    inner.className = `puck-disc ${disc === 'red' ? 'is-red' : 'is-yellow'}`;
    wrapper.appendChild(inner);
    return wrapper;
  }

  function clearBoardDom() {
    cancelActiveDrop();
    els.pucksLayer.innerHTML = '';
    els.winLayer.innerHTML = '';
    appState.renderedDiscs = createEmptyGrid();
    appState.puckElements = createEmptyGrid();
    appState.pendingMove = null;
    appState.deferredFinishRender = false;
  }

  function cancelActiveDrop() {
    if (appState.activeDrop && typeof appState.activeDrop.cancel === 'function') {
      appState.activeDrop.cancel();
    }
    appState.activeDrop = null;
  }

  function animateDrop(puckEl, targetRow, targetCol, onComplete) {
    cancelActiveDrop();

    const boardH = els.boardFrame.clientHeight;
    const cellSize = boardH / ROWS;
    const skipMotion = reducedMotionQuery && reducedMotionQuery.matches;

    if (!cellSize || cellSize <= 0 || skipMotion) {
      puckEl.style.setProperty('--row', String(targetRow));
      puckEl.style.transform = '';
      if (typeof onComplete === 'function') onComplete();
      return;
    }

    const startY = -cellSize * 0.96;
    const targetY = targetRow * cellSize;
    const distance = targetY - startY;

    // Fit total duration smoothly from ~260ms (row 0) to ~450ms (row 5)
    // With 2 damped bounces at restitution e=0.26, total time ~= 1.655 * sqrt(2 * dist / g)
    const targetDurationSec = 0.26 + (targetRow / (ROWS - 1)) * 0.19;
    const factor = 1.655;
    const gravity = (2 * distance * factor * factor) / (targetDurationSec * targetDurationSec);
    const restitution = 0.26;
    const maxBounces = 2;

    let y = startY;
    let vy = 0;
    let bounces = 0;
    let lastTime = performance.now();
    let rafId = 0;
    let cancelled = false;

    puckEl.style.transform = `translate3d(0, ${y.toFixed(2)}px, 0)`;

    const finish = () => {
      if (cancelled) return;
      appState.activeDrop = null;
      puckEl.style.setProperty('--row', String(targetRow));
      puckEl.style.transform = '';
      if (typeof onComplete === 'function') onComplete();
    };

    const step = (now) => {
      if (cancelled) return;
      let dt = (now - lastTime) / 1000;
      lastTime = now;
      if (dt < 0) dt = 0;
      if (dt > 0.032) dt = 0.032;

      // Integrate in small sub-steps so bounce timing stays crisp on 60Hz & 120Hz displays
      const subSteps = 2;
      const subDt = dt / subSteps;
      for (let i = 0; i < subSteps; i += 1) {
        vy += gravity * subDt;
        y += vy * subDt;
        if (y >= targetY) {
          y = targetY;
          if (bounces === 0 && typeof navigator.vibrate === 'function') {
            try {
              navigator.vibrate(10);
            } catch (_) {
              // Ignore vibration blocks
            }
          }
          bounces += 1;
          if (bounces > maxBounces) {
            finish();
            return;
          }
          vy = -vy * restitution;
        }
      }

      puckEl.style.transform = `translate3d(0, ${y.toFixed(2)}px, 0)`;
      rafId = requestAnimationFrame(step);
    };

    appState.activeDrop = {
      row: targetRow,
      col: targetCol,
      cancel: () => {
        cancelled = true;
        if (rafId) cancelAnimationFrame(rafId);
      },
    };

    rafId = requestAnimationFrame(step);
  }

  function findLowestEmptyRow(board, col) {
    if (!board || col < 0 || col >= COLS) return -1;
    for (let r = ROWS - 1; r >= 0; r -= 1) {
      if (board[r][col] === null) return r;
    }
    return -1;
  }

  function isColumnFull(board, col) {
    if (!board || col < 0 || col >= COLS) return true;
    return board[0][col] !== null;
  }

  function isGameFinishedStatus(status) {
    if (!status) return false;
    return status === 'draw' || (typeof status === 'object' && 'won' in status);
  }

  function reconcileBoard(snap) {
    const isRoundReset =
      appState.lastKnownRound !== null &&
      (snap.round !== appState.lastKnownRound ||
        (snap.move_count === 0 && appState.lastKnownMoveCount > 0));

    if (isRoundReset) {
      clearBoardDom();
    }

    const isInitialLoad = appState.lastKnownMoveCount === null;
    const isNewMove =
      !isInitialLoad &&
      snap.last_move !== null &&
      snap.move_count > appState.lastKnownMoveCount;

    let startedNewAnimation = false;

    for (let r = 0; r < ROWS; r += 1) {
      for (let c = 0; c < COLS; c += 1) {
        const serverDisc = snap.board[r][c];
        const rendered = appState.renderedDiscs[r][c];

        if (serverDisc === null && rendered !== null) {
          const el = appState.puckElements[r][c];
          if (el && el.parentNode) el.parentNode.removeChild(el);
          appState.puckElements[r][c] = null;
          appState.renderedDiscs[r][c] = null;
        } else if (serverDisc !== null && rendered !== serverDisc) {
          const oldEl = appState.puckElements[r][c];
          if (oldEl && oldEl.parentNode) oldEl.parentNode.removeChild(oldEl);

          const puckEl = createPuckElement(r, c, serverDisc);
          els.pucksLayer.appendChild(puckEl);
          appState.puckElements[r][c] = puckEl;
          appState.renderedDiscs[r][c] = serverDisc;

          const matchesLastMove =
            isNewMove &&
            snap.last_move &&
            snap.last_move.row === r &&
            snap.last_move.col === c &&
            snap.last_move.disc === serverDisc;

          if (matchesLastMove) {
            startedNewAnimation = true;
            animateDrop(puckEl, r, c, () => {
              renderEndStateOverlays(appState.snapshot);
            });
          }
        }
      }
    }

    // Update last-move marker highlight
    for (let r = 0; r < ROWS; r += 1) {
      for (let c = 0; c < COLS; c += 1) {
        const el = appState.puckElements[r][c];
        if (!el) continue;
        const isLast =
          snap.last_move &&
          snap.last_move.row === r &&
          snap.last_move.col === c &&
          !isGameFinishedStatus(snap.status);
        el.classList.toggle('is-last', Boolean(isLast));
      }
    }

    appState.lastKnownRound = snap.round;
    appState.lastKnownMoveCount = snap.move_count;

    if (startedNewAnimation || appState.activeDrop) {
      appState.deferredFinishRender = isGameFinishedStatus(snap.status);
      if (!isGameFinishedStatus(snap.status)) {
        renderEndStateOverlays(snap);
      } else {
        // Keep win rings & gameover bar hidden until the dropping puck lands
        els.winLayer.innerHTML = '';
        els.gameoverBar.hidden = true;
      }
    } else {
      renderEndStateOverlays(snap);
    }
  }

  function renderEndStateOverlays(snap) {
    appState.deferredFinishRender = false;
    if (!snap) return;

    const winningCells = Array.isArray(snap.winning_cells) ? snap.winning_cells : [];
    const hasWin = winningCells.length > 0;
    const winSet = new Set(winningCells.map((cell) => `${cell.row},${cell.col}`));

    for (let r = 0; r < ROWS; r += 1) {
      for (let c = 0; c < COLS; c += 1) {
        const el = appState.puckElements[r][c];
        if (!el) continue;
        el.classList.toggle('is-dimmed', hasWin && !winSet.has(`${r},${c}`));
      }
    }

    els.winLayer.innerHTML = '';
    if (hasWin) {
      for (const cell of winningCells) {
        const ring = document.createElement('div');
        ring.className = 'win-ring';
        ring.style.setProperty('--row', String(cell.row));
        ring.style.setProperty('--col', String(cell.col));
        els.winLayer.appendChild(ring);
      }
    }

    const finished = isGameFinishedStatus(snap.status);
    if (!finished) {
      els.gameoverBar.hidden = true;
      return;
    }

    const redName = snap.red ? snap.red.name : 'Red';
    const yellowName = snap.yellow ? snap.yellow.name : 'Yellow';

    if (snap.status === 'draw') {
      els.gameoverTitle.textContent = "It's a draw!";
    } else if (typeof snap.status === 'object' && snap.status.won) {
      const winnerDisc = snap.status.won.winner;
      const winnerName = winnerDisc === 'red' ? redName : yellowName;
      els.gameoverTitle.textContent =
        winnerDisc === snap.you ? 'You win!' : `${winnerName} wins!`;
    }

    const me = snap.you === 'red' ? snap.red : snap.yellow;
    const partner = snap.you === 'red' ? snap.yellow : snap.red;
    const partnerName = partner ? partner.name : 'Partner';
    const meWants = Boolean(me && me.wants_rematch);
    const partnerWants = Boolean(partner && partner.wants_rematch);

    if (meWants && !partnerWants) {
      els.rematchHint.textContent = `Waiting for ${partnerName}...`;
      els.btnPlayAgain.disabled = true;
      els.btnPlayAgain.textContent = 'Waiting...';
    } else if (!meWants && partnerWants) {
      els.rematchHint.textContent = `${partnerName} wants a rematch!`;
      els.btnPlayAgain.disabled = false;
      els.btnPlayAgain.textContent = 'Play Again';
    } else {
      els.rematchHint.textContent = `Round ${snap.round} complete`;
      els.btnPlayAgain.disabled = false;
      els.btnPlayAgain.textContent = 'Play Again';
    }

    els.gameoverBar.hidden = false;
    updateTurnBanner();
  }

  // =========================================================================
  // Othello Board Rendering & 3D Overturn Animation
  // =========================================================================

  function initOthelloGrid() {
    if (!els.othelloGrid) return;
    const existing = els.othelloGrid.querySelectorAll('.othello-cell');
    if (existing.length !== OTHELLO_SIZE * OTHELLO_SIZE) {
      els.othelloGrid.innerHTML = '';
      for (let r = 0; r < OTHELLO_SIZE; r += 1) {
        for (let c = 0; c < OTHELLO_SIZE; c += 1) {
          const btn = document.createElement('button');
          btn.className = 'othello-cell';
          btn.type = 'button';
          btn.dataset.row = String(r);
          btn.dataset.col = String(c);
          btn.setAttribute('aria-label', `Row ${r + 1} Column ${c + 1}`);
          els.othelloGrid.appendChild(btn);
        }
      }
    }

    const cells = els.othelloGrid.querySelectorAll('.othello-cell');
    appState.othelloCells = createEmptyOthelloGrid();
    cells.forEach((cell) => {
      const r = Number(cell.dataset.row);
      const c = Number(cell.dataset.col);
      if (
        Number.isInteger(r) &&
        Number.isInteger(c) &&
        r >= 0 &&
        r < OTHELLO_SIZE &&
        c >= 0 &&
        c < OTHELLO_SIZE
      ) {
        appState.othelloCells[r][c] = cell;
      }
    });
  }

  function clearOthelloFinishTimer() {
    if (appState.othelloFinishTimer) {
      clearTimeout(appState.othelloFinishTimer);
      appState.othelloFinishTimer = null;
    }
  }

  function clearOthelloDom() {
    clearOthelloFinishTimer();
    appState.othelloFlipUntil = 0;
    appState.deferredFinishRender = false;
    appState.othelloRendered = createEmptyOthelloGrid();
    appState.othelloDiscEls = createEmptyOthelloGrid();

    if (els.othelloGrid) {
      els.othelloGrid.classList.remove('is-valid-black', 'is-valid-white');
    }

    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const cellBtn = appState.othelloCells[r]?.[c];
        if (!cellBtn) continue;
        cellBtn.innerHTML = '';
        cellBtn.classList.remove('is-valid');
        cellBtn.disabled = true;
        cellBtn.setAttribute('aria-label', `Row ${r + 1} Column ${c + 1}`);
      }
    }

    renderOthelloDiscCounts({ red: 2, yellow: 2 });
  }

  function computeOthelloFlips(board, row, col, disc) {
    if (
      !board ||
      row < 0 ||
      row >= OTHELLO_SIZE ||
      col < 0 ||
      col >= OTHELLO_SIZE ||
      board[row]?.[col] !== null
    ) {
      return [];
    }

    const opponent = disc === 'red' ? 'yellow' : 'red';
    const flipped = [];

    for (const [dr, dc] of OTHELLO_DIRS) {
      const ray = [];
      let step = 1;
      while (true) {
        const nr = row + dr * step;
        const nc = col + dc * step;
        if (nr < 0 || nr >= OTHELLO_SIZE || nc < 0 || nc >= OTHELLO_SIZE) {
          break;
        }
        const cellDisc = board[nr][nc];
        if (cellDisc === opponent) {
          ray.push({ row: nr, col: nc });
          step += 1;
        } else if (cellDisc === disc) {
          if (ray.length > 0) {
            flipped.push(...ray);
          }
          break;
        } else {
          break;
        }
      }
    }

    flipped.sort((a, b) => {
      const distA = Math.max(Math.abs(row - a.row), Math.abs(col - a.col));
      const distB = Math.max(Math.abs(row - b.row), Math.abs(col - b.col));
      if (distA !== distB) return distA - distB;
      if (a.row !== b.row) return a.row - b.row;
      return a.col - b.col;
    });

    return flipped;
  }

  function countOthelloDiscs(board) {
    let red = 0;
    let yellow = 0;
    if (!board) return { red, yellow };
    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        if (board[r]?.[c] === 'red') red += 1;
        else if (board[r]?.[c] === 'yellow') yellow += 1;
      }
    }
    return { red, yellow };
  }

  function createOthelloDiscElement(disc) {
    const discEl = document.createElement('span');
    discEl.className = `othello-disc ${disc === 'red' ? 'is-black' : 'is-white'}`;
    discEl.setAttribute('aria-hidden', 'true');

    const blackFace = document.createElement('span');
    blackFace.className = 'othello-face face-black';
    const whiteFace = document.createElement('span');
    whiteFace.className = 'othello-face face-white';

    discEl.appendChild(blackFace);
    discEl.appendChild(whiteFace);
    return discEl;
  }

  function setOthelloDiscSide(discEl, disc) {
    discEl.classList.toggle('is-black', disc === 'red');
    discEl.classList.toggle('is-white', disc === 'yellow');
  }

  function renderOthelloDiscCounts(counts) {
    const redCount = counts && typeof counts.red === 'number' ? counts.red : 0;
    const yellowCount = counts && typeof counts.yellow === 'number' ? counts.yellow : 0;
    if (els.redDiscCount) {
      els.redDiscCount.textContent = String(redCount);
      els.redDiscCount.setAttribute('aria-label', `Black discs: ${redCount}`);
    }
    if (els.yellowDiscCount) {
      els.yellowDiscCount.textContent = String(yellowCount);
      els.yellowDiscCount.setAttribute('aria-label', `White discs: ${yellowCount}`);
    }
  }

  function reconcileOthelloBoard(snap) {
    if (!snap || !snap.othello) return;

    const isRoundReset =
      appState.lastKnownRound !== null &&
      (snap.round !== appState.lastKnownRound ||
        (snap.move_count === 0 && appState.lastKnownMoveCount > 0));

    if (isRoundReset) {
      clearOthelloDom();
    }

    const isInitialLoad = appState.lastKnownMoveCount === null;
    const isSingleStepNewMove =
      !isInitialLoad &&
      snap.last_move !== null &&
      snap.move_count === appState.lastKnownMoveCount + 1;
    const skipMotion = reducedMotionQuery && reducedMotionQuery.matches;

    const flipIndexMap = new Map();
    if (isSingleStepNewMove && Array.isArray(snap.othello.last_flipped)) {
      snap.othello.last_flipped.forEach((cell, idx) => {
        flipIndexMap.set(`${cell.row},${cell.col}`, idx);
      });
    }

    if (isSingleStepNewMove || isInitialLoad) {
      for (let r = 0; r < OTHELLO_SIZE; r += 1) {
        for (let c = 0; c < OTHELLO_SIZE; c += 1) {
          const el = appState.othelloDiscEls[r]?.[c];
          if (el) el.classList.remove('is-placed');
        }
      }
    }

    let maxFlipDelay = -1;
    let sawBoardChange = false;

    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const serverDisc = snap.othello.board[r][c];
        const rendered = appState.othelloRendered[r][c];
        const cellBtn = appState.othelloCells[r]?.[c];
        if (!cellBtn) continue;

        if (serverDisc === null && rendered !== null) {
          cellBtn.innerHTML = '';
          appState.othelloDiscEls[r][c] = null;
          appState.othelloRendered[r][c] = null;
          sawBoardChange = true;
        } else if (serverDisc !== null && rendered === null) {
          cellBtn.innerHTML = '';
          const discEl = createOthelloDiscElement(serverDisc);
          const matchesLastMove =
            isSingleStepNewMove &&
            !skipMotion &&
            snap.last_move &&
            snap.last_move.row === r &&
            snap.last_move.col === c &&
            snap.last_move.disc === serverDisc;

          if (matchesLastMove) {
            discEl.classList.add('is-placed');
          }

          cellBtn.appendChild(discEl);
          appState.othelloDiscEls[r][c] = discEl;
          appState.othelloRendered[r][c] = serverDisc;
          sawBoardChange = true;
        } else if (serverDisc !== null && rendered !== serverDisc) {
          const discEl = appState.othelloDiscEls[r][c];
          if (discEl) {
            if (isSingleStepNewMove && !skipMotion) {
              const idx = flipIndexMap.get(`${r},${c}`);
              const delay = idx !== undefined ? Math.min(idx * 45, 220) : 0;
              maxFlipDelay = Math.max(maxFlipDelay, delay);
              discEl.style.transitionDelay = `${delay}ms`;
            } else {
              discEl.style.transitionDelay = '0ms';
            }
            discEl.classList.remove('is-placed');
            setOthelloDiscSide(discEl, serverDisc);
          } else {
            cellBtn.innerHTML = '';
            const freshEl = createOthelloDiscElement(serverDisc);
            cellBtn.appendChild(freshEl);
            appState.othelloDiscEls[r][c] = freshEl;
          }
          appState.othelloRendered[r][c] = serverDisc;
          sawBoardChange = true;
        }
      }
    }

    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const discEl = appState.othelloDiscEls[r]?.[c];
        if (!discEl) continue;
        const isLast =
          snap.last_move &&
          snap.last_move.row === r &&
          snap.last_move.col === c &&
          !isGameFinishedStatus(snap.status);
        discEl.classList.toggle('is-last', Boolean(isLast));
      }
    }

    renderOthelloDiscCounts(snap.othello.counts);

    appState.lastKnownRound = snap.round;
    appState.lastKnownMoveCount = snap.move_count;

    if (isGameFinishedStatus(snap.status)) {
      if (sawBoardChange && maxFlipDelay >= 0 && !skipMotion) {
        const waitMs = Math.max(380, maxFlipDelay + 340);
        appState.othelloFlipUntil = performance.now() + waitMs;
      }

      const remaining = skipMotion
        ? 0
        : Math.max(0, appState.othelloFlipUntil - performance.now());

      if (remaining > 20) {
        appState.deferredFinishRender = true;
        els.gameoverBar.hidden = true;
        clearOthelloFinishTimer();
        appState.othelloFinishTimer = setTimeout(() => {
          appState.othelloFinishTimer = null;
          if (appState.snapshot && appState.activeGame === 'othello') {
            renderOthelloEndState(appState.snapshot);
          }
        }, remaining);
      } else {
        renderOthelloEndState(snap);
      }
    } else {
      renderOthelloEndState(snap);
    }
  }

  function renderOthelloEndState(snap) {
    clearOthelloFinishTimer();
    appState.deferredFinishRender = false;
    if (!snap) return;

    const winningCells = Array.isArray(snap.winning_cells) ? snap.winning_cells : [];
    const isWon = typeof snap.status === 'object' && snap.status !== null && 'won' in snap.status;
    const hasWin = isWon && winningCells.length > 0;
    const winSet = new Set(winningCells.map((cell) => `${cell.row},${cell.col}`));

    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const discEl = appState.othelloDiscEls[r]?.[c];
        if (!discEl) continue;
        const isWinnerCell = hasWin && winSet.has(`${r},${c}`);
        discEl.classList.toggle('is-winner-disc', isWinnerCell);
        discEl.classList.toggle('is-loser-disc', hasWin && !isWinnerCell);
      }
    }

    const finished = isGameFinishedStatus(snap.status);
    if (!finished) {
      els.gameoverBar.hidden = true;
      return;
    }

    const redName = snap.red ? snap.red.name : 'Black';
    const yellowName = snap.yellow ? snap.yellow.name : 'White';
    const counts = snap.othello ? snap.othello.counts : countOthelloDiscs(appState.othelloRendered);
    const scoreText = `${counts.red} \u2013 ${counts.yellow}`;

    if (snap.status === 'draw') {
      els.gameoverTitle.textContent = `It's a draw! ${scoreText}`;
    } else if (typeof snap.status === 'object' && snap.status.won) {
      const winnerDisc = snap.status.won.winner;
      const winnerName = winnerDisc === 'red' ? redName : yellowName;
      els.gameoverTitle.textContent =
        winnerDisc === snap.you
          ? `You win! ${scoreText}`
          : `${winnerName} wins! ${scoreText}`;
    }

    const me = snap.you === 'red' ? snap.red : snap.yellow;
    const partner = snap.you === 'red' ? snap.yellow : snap.red;
    const partnerName = partner ? partner.name : 'Partner';
    const meWants = Boolean(me && me.wants_rematch);
    const partnerWants = Boolean(partner && partner.wants_rematch);

    if (meWants && !partnerWants) {
      els.rematchHint.textContent = `Waiting for ${partnerName}...`;
      els.btnPlayAgain.disabled = true;
      els.btnPlayAgain.textContent = 'Waiting...';
    } else if (!meWants && partnerWants) {
      els.rematchHint.textContent = `${partnerName} wants a rematch!`;
      els.btnPlayAgain.disabled = false;
      els.btnPlayAgain.textContent = 'Play Again';
    } else {
      els.rematchHint.textContent = `Round ${snap.round} complete`;
      els.btnPlayAgain.disabled = false;
      els.btnPlayAgain.textContent = 'Play Again';
    }

    els.gameoverBar.hidden = false;
    updateTurnBanner();
  }

  function updateOthelloInteractionState() {
    const snap = appState.snapshot;
    const active = canPlayerAct() && appState.activeGame === 'othello' && Boolean(snap?.othello);

    const validSet = new Set();
    if (active && Array.isArray(snap.othello.valid_moves)) {
      for (const mv of snap.othello.valid_moves) {
        validSet.add(`${mv.row},${mv.col}`);
      }
    }

    if (els.othelloGrid) {
      els.othelloGrid.classList.toggle('is-valid-black', active && snap?.you === 'red');
      els.othelloGrid.classList.toggle('is-valid-white', active && snap?.you === 'yellow');
    }

    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const cellBtn = appState.othelloCells[r]?.[c];
        if (!cellBtn) continue;

        const occ = appState.othelloRendered[r]?.[c];
        const isValid = active && occ === null && validSet.has(`${r},${c}`);

        cellBtn.classList.toggle('is-valid', isValid);
        cellBtn.disabled = !isValid;

        if (occ === null) {
          const existingDot = cellBtn.querySelector('.othello-hint-dot');
          if (isValid && !existingDot) {
            const dot = document.createElement('span');
            dot.className = 'othello-hint-dot';
            dot.setAttribute('aria-hidden', 'true');
            cellBtn.appendChild(dot);
          } else if (!isValid && existingDot) {
            cellBtn.removeChild(existingDot);
          }
        }

        const base = `Row ${r + 1} Column ${c + 1}`;
        if (occ === 'red') {
          cellBtn.setAttribute('aria-label', `${base}, Black`);
        } else if (occ === 'yellow') {
          cellBtn.setAttribute('aria-label', `${base}, White`);
        } else if (isValid) {
          cellBtn.setAttribute('aria-label', `${base}, Valid move`);
        } else {
          cellBtn.setAttribute('aria-label', base);
        }
      }
    }
  }

  function attemptPlace(row, col) {
    const snap = appState.snapshot;
    if (!canPlayerAct() || appState.activeGame !== 'othello') return;
    if (!snap || !snap.othello) return;
    if (row < 0 || row >= OTHELLO_SIZE || col < 0 || col >= OTHELLO_SIZE) return;

    const isServerValid = Array.isArray(snap.othello.valid_moves)
      ? snap.othello.valid_moves.some((m) => m.row === row && m.col === col)
      : false;
    if (!isServerValid) return;

    const you = snap.you;
    const opponent = you === 'red' ? 'yellow' : 'red';
    const flipped = computeOthelloFlips(snap.othello.board, row, col, you);
    if (flipped.length === 0) return;

    const expectedMoveCount = snap.move_count;
    const skipMotion = reducedMotionQuery && reducedMotionQuery.matches;

    appState.pendingMove = {
      game: 'othello',
      row,
      col,
      disc: you,
      opponentDisc: opponent,
      expectedMoveCount,
      flipped,
    };

    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const el = appState.othelloDiscEls[r]?.[c];
        if (!el) continue;
        el.classList.remove('is-placed', 'is-last');
      }
    }

    const targetCell = appState.othelloCells[row]?.[col];
    if (targetCell) {
      targetCell.innerHTML = '';
      const placedEl = createOthelloDiscElement(you);
      if (!skipMotion) {
        placedEl.classList.add('is-placed');
      }
      placedEl.classList.add('is-last');
      targetCell.appendChild(placedEl);
      appState.othelloDiscEls[row][col] = placedEl;
      appState.othelloRendered[row][col] = you;
    }

    flipped.forEach((pos, idx) => {
      const fEl = appState.othelloDiscEls[pos.row]?.[pos.col];
      if (fEl) {
        const delay = skipMotion ? 0 : Math.min(idx * 45, 220);
        fEl.style.transitionDelay = `${delay}ms`;
        setOthelloDiscSide(fEl, you);
      }
      appState.othelloRendered[pos.row][pos.col] = you;
    });

    const maxDelay = flipped.length > 0 ? Math.min((flipped.length - 1) * 45, 220) : 0;
    appState.othelloFlipUntil = skipMotion ? 0 : performance.now() + Math.max(380, maxDelay + 340);
    appState.lastKnownMoveCount = expectedMoveCount + 1;

    renderOthelloDiscCounts(countOthelloDiscs(appState.othelloRendered));
    updateTurnBanner();
    updateOthelloInteractionState();

    sendWsJson({
      type: 'place',
      row,
      col,
      expected_move_count: expectedMoveCount,
    });
  }

  function renderGameState(snap) {
    if (!snap) return;

    const isOthello = snap.game === 'othello';
    syncGameModeUi(isOthello ? 'othello' : 'connect4');

    // Header players & scores
    const red = snap.red;
    const yellow = snap.yellow;
    const isPlaying = snap.status === 'playing';

    els.redName.textContent = red ? red.name : 'Waiting...';
    els.redTag.textContent =
      snap.you === 'red'
        ? 'You'
        : red && !red.connected
          ? 'Offline'
          : isOthello
            ? 'Black'
            : 'Red';
    els.redDot.className = 'status-dot ' + (red ? (red.connected ? 'is-online' : 'is-offline') : '');
    els.playerRed.classList.toggle('is-active-turn', isPlaying && snap.turn === 'red');
    els.playerRed.classList.toggle('is-disconnected', Boolean(red && !red.connected));

    els.yellowName.textContent = yellow ? yellow.name : 'Waiting...';
    els.yellowTag.textContent =
      snap.you === 'yellow'
        ? 'You'
        : yellow
          ? yellow.connected
            ? isOthello
              ? 'White'
              : 'Yellow'
            : 'Offline'
          : 'Open';
    els.yellowDot.className =
      'status-dot ' + (yellow ? (yellow.connected ? 'is-online' : 'is-offline') : '');
    els.playerYellow.classList.toggle('is-active-turn', isPlaying && snap.turn === 'yellow');
    els.playerYellow.classList.toggle('is-disconnected', Boolean(yellow && !yellow.connected));

    els.scoreRed.textContent = String(snap.scores ? snap.scores.red : 0);
    els.scoreYellow.textContent = String(snap.scores ? snap.scores.yellow : 0);
    els.roomCodeText.textContent = snap.code || appState.roomCode || '------';
    els.waitingCodeDisplay.textContent = formatWaitingCode(snap.code || appState.roomCode);

    // Waiting vs Closed overlays
    els.waitingCard.hidden = snap.status !== 'waiting';

    if (snap.status === 'closed') {
      const who = snap.closed_by || 'Your partner';
      els.closedTitle.textContent = 'Session Ended';
      els.closedMessage.textContent = `${who} left the game.`;
      els.closedModal.hidden = false;
      saveActiveRoom(null);
    } else {
      els.closedModal.hidden = true;
    }

    if (isOthello) {
      reconcileOthelloBoard(snap);
      updateTurnBanner();
      updateOthelloInteractionState();
    } else {
      reconcileBoard(snap);
      updateTurnBanner();
      updateColumnInteractionState();
    }
  }

  function updateTurnBanner() {
    const snap = appState.snapshot;
    els.turnBanner.classList.remove('is-your-turn', 'is-win', 'is-reconnecting');

    if (appState.wsStatus === 'reconnecting' || appState.wsStatus === 'connecting') {
      els.turnBanner.textContent = snap ? 'Reconnecting...' : 'Connecting to room...';
      els.turnBanner.classList.add('is-reconnecting');
      return;
    }

    if (!snap) {
      els.turnBanner.textContent = 'Connecting...';
      return;
    }

    if (snap.status === 'waiting') {
      els.turnBanner.textContent = 'Waiting for partner...';
      return;
    }

    const isOthello = snap.game === 'othello' || appState.activeGame === 'othello';

    if (appState.deferredFinishRender) {
      const partner = snap.you === 'red' ? snap.yellow : snap.red;
      const partnerName = partner ? partner.name : 'Partner';
      els.turnBanner.textContent =
        snap.last_move && snap.last_move.disc === snap.you
          ? isOthello
            ? 'Flipping...'
            : 'Dropping...'
          : `${partnerName}'s turn`;
      return;
    }

    if (snap.status === 'playing') {
      const partner = snap.you === 'red' ? snap.yellow : snap.red;
      const partnerName = partner ? partner.name : 'Partner';

      if (isOthello && snap.othello && snap.othello.passed_by && !appState.pendingMove) {
        if (snap.othello.passed_by === snap.you) {
          els.turnBanner.textContent = `No moves for you \u2014 ${partnerName}'s turn`;
        } else {
          els.turnBanner.textContent = `${partnerName} had no moves \u2014 Your turn!`;
          if (snap.turn === snap.you) {
            els.turnBanner.classList.add('is-your-turn');
          }
        }
        return;
      }

      if (snap.turn === snap.you && !appState.pendingMove) {
        els.turnBanner.textContent = 'Your turn';
        els.turnBanner.classList.add('is-your-turn');
      } else {
        els.turnBanner.textContent = `${partnerName}'s turn`;
      }
      return;
    }

    const othelloScoreSuffix =
      isOthello && snap.othello
        ? ` ${snap.othello.counts.red} \u2013 ${snap.othello.counts.yellow}`
        : '';

    if (snap.status === 'draw') {
      els.turnBanner.textContent = `It's a draw!${othelloScoreSuffix}`;
      els.turnBanner.classList.add('is-win');
      return;
    }

    if (typeof snap.status === 'object' && snap.status.won) {
      const winnerDisc = snap.status.won.winner;
      const winnerObj = winnerDisc === 'red' ? snap.red : snap.yellow;
      const winnerName = winnerObj ? winnerObj.name : winnerDisc;
      els.turnBanner.textContent =
        winnerDisc === snap.you
          ? `You win!${othelloScoreSuffix}`
          : `${winnerName} wins!${othelloScoreSuffix}`;
      els.turnBanner.classList.add('is-win');
      return;
    }

    if (snap.status === 'closed') {
      const who = snap.closed_by || 'Partner';
      els.turnBanner.textContent = `${who} left the game`;
    }
  }

  function updateConnectionIndicator() {
    els.connDot.classList.remove('is-open', 'is-closed');
    if (appState.wsStatus === 'open') {
      els.connDot.classList.add('is-open');
    } else if (appState.wsStatus === 'closed') {
      els.connDot.classList.add('is-closed');
    }
    updateTurnBanner();
  }

  function canPlayerAct() {
    const snap = appState.snapshot;
    return Boolean(
      snap &&
        snap.status === 'playing' &&
        snap.turn === snap.you &&
        !appState.pendingMove &&
        appState.ws &&
        appState.ws.readyState === WebSocket.OPEN
    );
  }

  function updateBoardInteractionState() {
    if (appState.activeGame === 'othello') {
      updateOthelloInteractionState();
    } else {
      updateColumnInteractionState();
    }
  }

  function updatePreviewPuck(colOverride) {
    const snap = appState.snapshot;
    if (!snap || snap.status !== 'playing' || appState.activeGame !== 'connect4') {
      els.previewPuck.hidden = true;
      els.colZones.forEach((zone) => zone.classList.remove('is-hovered'));
      return;
    }

    const activeCol =
      typeof colOverride === 'number' ? colOverride : appState.previewCol;
    const clampedCol = Math.max(0, Math.min(COLS - 1, activeCol));
    appState.previewCol = clampedCol;

    const myDiscClass = snap.you === 'red' ? 'is-red' : 'is-yellow';
    let discEl = els.previewPuck.firstElementChild;
    if (!discEl) {
      discEl = document.createElement('div');
      els.previewPuck.appendChild(discEl);
    }
    const targetClass = `puck-disc ${myDiscClass}`;
    if (discEl.className !== targetClass) {
      discEl.className = targetClass;
    }
    els.previewPuck.style.setProperty('--preview-col', String(clampedCol));

    const canAct = canPlayerAct();
    const colFull = isColumnFull(snap.board, clampedCol);

    els.previewPuck.hidden = !canAct;
    els.previewPuck.classList.toggle('is-dimmed', !canAct || colFull);

    els.colZones.forEach((zone, idx) => {
      const highlight =
        idx === clampedCol &&
        canAct &&
        !colFull &&
        (appState.isHoveringBoard || appState.activeTouchPointerId !== null);
      zone.classList.toggle('is-hovered', highlight);
    });
  }

  function updateColumnInteractionState() {
    const snap = appState.snapshot;
    const active = canPlayerAct() && appState.activeGame === 'connect4';

    els.colZones.forEach((zone, col) => {
      const full = snap ? isColumnFull(snap.board, col) : true;
      zone.disabled = !active || full;
    });

    updatePreviewPuck();
  }

  function attemptDrop(col) {
    const snap = appState.snapshot;
    if (!canPlayerAct() || appState.activeGame !== 'connect4') return;
    if (col < 0 || col >= COLS) return;

    const targetRow = findLowestEmptyRow(snap.board, col);
    if (targetRow < 0) return;

    const disc = snap.you;
    const expectedMoveCount = snap.move_count;

    // Optimistically lock & animate immediately on frame 0
    appState.pendingMove = {
      game: 'connect4',
      col,
      row: targetRow,
      disc,
      expectedMoveCount,
    };

    const puckEl = createPuckElement(targetRow, col, disc);
    els.pucksLayer.appendChild(puckEl);
    appState.puckElements[targetRow][col] = puckEl;
    appState.renderedDiscs[targetRow][col] = disc;
    appState.lastKnownMoveCount = expectedMoveCount + 1;

    updateTurnBanner();
    updateColumnInteractionState();

    animateDrop(puckEl, targetRow, col, () => {
      if (appState.deferredFinishRender && appState.snapshot) {
        appState.deferredFinishRender = false;
        renderEndStateOverlays(appState.snapshot);
      }
    });

    sendWsJson({
      type: 'drop',
      col,
      expected_move_count: expectedMoveCount,
    });
  }

  function rollbackPendingMove() {
    const pending = appState.pendingMove;
    if (!pending) return;

    if (pending.game === 'othello') {
      clearOthelloFinishTimer();
      appState.othelloFlipUntil = 0;
      appState.deferredFinishRender = false;

      const cellBtn = appState.othelloCells[pending.row]?.[pending.col];
      if (cellBtn) {
        cellBtn.innerHTML = '';
      }
      if (appState.othelloDiscEls[pending.row]) {
        appState.othelloDiscEls[pending.row][pending.col] = null;
      }
      if (appState.othelloRendered[pending.row]) {
        appState.othelloRendered[pending.row][pending.col] = null;
      }

      if (Array.isArray(pending.flipped)) {
        for (const pos of pending.flipped) {
          const fEl = appState.othelloDiscEls[pos.row]?.[pos.col];
          if (fEl) {
            fEl.style.transitionDelay = '0ms';
            setOthelloDiscSide(fEl, pending.opponentDisc);
          }
          if (appState.othelloRendered[pos.row]) {
            appState.othelloRendered[pos.row][pos.col] = pending.opponentDisc;
          }
        }
      }

      appState.pendingMove = null;
      if (appState.snapshot) {
        appState.lastKnownMoveCount = appState.snapshot.move_count;
        renderGameState(appState.snapshot);
      }
      return;
    }

    if (
      appState.activeDrop &&
      appState.activeDrop.row === pending.row &&
      appState.activeDrop.col === pending.col
    ) {
      cancelActiveDrop();
    }

    const el = appState.puckElements[pending.row]?.[pending.col];
    if (el && el.parentNode) {
      el.parentNode.removeChild(el);
    }
    if (appState.puckElements[pending.row]) {
      appState.puckElements[pending.row][pending.col] = null;
    }
    if (appState.renderedDiscs[pending.row]) {
      appState.renderedDiscs[pending.row][pending.col] = null;
    }

    appState.pendingMove = null;
    if (appState.snapshot) {
      appState.lastKnownMoveCount = appState.snapshot.move_count;
      renderGameState(appState.snapshot);
    }
  }

  // =========================================================================
  // WebSocket Lifecycle, Heartbeat & Reconnection
  // =========================================================================

  function clearTimers() {
    if (appState.reconnectTimer) {
      clearTimeout(appState.reconnectTimer);
      appState.reconnectTimer = null;
    }
    if (appState.heartbeatTimer) {
      clearInterval(appState.heartbeatTimer);
      appState.heartbeatTimer = null;
    }
    if (appState.pongTimer) {
      clearTimeout(appState.pongTimer);
      appState.pongTimer = null;
    }
    appState.awaitingPong = false;
  }

  function cleanupConnectionAndBoard() {
    appState.intentionalLeave = true;
    appState.terminalStop = true;
    clearTimers();
    if (appState.ws) {
      try {
        appState.ws.onopen = null;
        appState.ws.onmessage = null;
        appState.ws.onerror = null;
        appState.ws.onclose = null;
        if (
          appState.ws.readyState === WebSocket.OPEN ||
          appState.ws.readyState === WebSocket.CONNECTING
        ) {
          appState.ws.close(1000, 'Client cleanup');
        }
      } catch (_) {
        // Ignore close errors
      }
      appState.ws = null;
    }
    appState.wsStatus = 'closed';
    clearBoardDom();
    clearOthelloDom();
    appState.lastKnownRound = null;
    appState.lastKnownMoveCount = null;
    els.waitingCard.hidden = true;
    els.gameoverBar.hidden = true;
    els.closedModal.hidden = true;
    els.previewPuck.hidden = true;
  }

  function sendWsJson(payload) {
    if (appState.ws && appState.ws.readyState === WebSocket.OPEN) {
      appState.ws.send(JSON.stringify(payload));
      return true;
    }
    return false;
  }

  function sendHeartbeatPing() {
    const ws = appState.ws;
    if (!ws || ws.readyState !== WebSocket.OPEN) return;
    if (appState.awaitingPong) return;

    appState.awaitingPong = true;
    ws.send('ping');
    appState.pongTimer = setTimeout(() => {
      appState.awaitingPong = false;
      if (appState.ws === ws) {
        try {
          ws.close();
        } catch (_) {
          // Ignore
        }
      }
    }, PONG_TIMEOUT_MS);
  }

  function startHeartbeat() {
    if (appState.heartbeatTimer) clearInterval(appState.heartbeatTimer);
    appState.heartbeatTimer = setInterval(sendHeartbeatPing, HEARTBEAT_INTERVAL_MS);
  }

  function enterGameRoom(code, gameKind = 'connect4') {
    cleanupConnectionAndBoard();
    const normalizedGame = normalizeGameKind(gameKind);
    syncGameModeUi(normalizedGame);
    els.redName.textContent = normalizedGame === 'othello' ? 'Black' : 'Red';
    els.redTag.textContent = normalizedGame === 'othello' ? 'Black' : 'Red';
    els.yellowName.textContent = 'Waiting...';
    els.yellowTag.textContent = normalizedGame === 'othello' ? 'White' : 'Yellow';
    els.scoreRed.textContent = '0';
    els.scoreYellow.textContent = '0';

    appState.roomCode = code;
    appState.snapshot = null;
    appState.intentionalLeave = false;
    appState.terminalStop = false;
    appState.reconnectAttempt = 0;

    saveActiveRoom(code);
    els.roomCodeText.textContent = code;
    els.waitingCodeDisplay.textContent = formatWaitingCode(code);
    els.waitingCard.hidden = true;
    els.gameoverBar.hidden = true;
    els.closedModal.hidden = true;
    showView('game');

    connectWebSocket();
  }

  function connectWebSocket() {
    if (!appState.roomCode || appState.intentionalLeave || appState.terminalStop) return;

    clearTimers();

    if (appState.ws) {
      try {
        appState.ws.onopen = null;
        appState.ws.onmessage = null;
        appState.ws.onerror = null;
        appState.ws.onclose = null;
        appState.ws.close();
      } catch (_) {
        // Ignore
      }
      appState.ws = null;
    }

    const seq = ++appState.wsConnSeq;
    const wsProto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const url =
      `${wsProto}//${window.location.host}/ws/${appState.roomCode}` +
      `?token=${encodeURIComponent(appState.token)}` +
      `&name=${encodeURIComponent(appState.playerName || 'Player')}`;

    appState.wsStatus = appState.reconnectAttempt > 0 ? 'reconnecting' : 'connecting';
    updateConnectionIndicator();

    let ws;
    try {
      ws = new WebSocket(url);
    } catch (_) {
      scheduleReconnect();
      return;
    }
    appState.ws = ws;

    ws.onopen = () => {
      if (seq !== appState.wsConnSeq) return;
      appState.wsStatus = 'open';
      appState.reconnectAttempt = 0;
      startHeartbeat();
      updateConnectionIndicator();
      updateBoardInteractionState();
      // Sync authoritative state if we already had a snapshot prior to reconnect
      if (appState.snapshot) {
        sendWsJson({ type: 'sync' });
      }
    };

    ws.onmessage = (event) => {
      if (seq !== appState.wsConnSeq) return;

      if (event.data === 'pong') {
        appState.awaitingPong = false;
        if (appState.pongTimer) {
          clearTimeout(appState.pongTimer);
          appState.pongTimer = null;
        }
        return;
      }

      let msg;
      try {
        msg = JSON.parse(event.data);
      } catch (_) {
        return;
      }

      if (msg.type === 'state' && msg.snapshot) {
        handleServerState(msg.snapshot);
      } else if (msg.type === 'error') {
        handleServerError(msg.code, msg.message);
      }
    };

    ws.onerror = () => {
      // onclose handles cleanup and reconnect
    };

    ws.onclose = (event) => {
      if (seq !== appState.wsConnSeq) return;
      clearTimers();
      appState.ws = null;

      if (appState.intentionalLeave || appState.terminalStop) {
        appState.wsStatus = 'closed';
        updateConnectionIndicator();
        return;
      }

      if (event.code === 4004) {
        appState.terminalStop = true;
        showLobbyView('Room not found or expired.');
        return;
      }

      if (event.code === 4009) {
        appState.terminalStop = true;
        showLobbyView('That room is already full.');
        return;
      }

      if (event.code === 4010) {
        appState.terminalStop = true;
        saveActiveRoom(null);
        if (appState.snapshot && appState.snapshot.status === 'closed') {
          appState.wsStatus = 'closed';
          updateConnectionIndicator();
          return;
        }
        if (!appState.snapshot) {
          showLobbyView('That game session has already ended.');
          return;
        }
        els.closedTitle.textContent = 'Session Ended';
        els.closedMessage.textContent = 'This game session has ended.';
        els.closedModal.hidden = false;
        appState.wsStatus = 'closed';
        updateConnectionIndicator();
        return;
      }

      if (event.code === 4000) {
        appState.terminalStop = true;
        saveActiveRoom(null);
        appState.wsStatus = 'closed';
        updateConnectionIndicator();
        els.waitingCard.hidden = true;
        els.closedTitle.textContent = 'Opened in Another Tab';
        els.closedMessage.textContent =
          'Your seat is now active in a newer browser tab.';
        els.closedModal.hidden = false;
        return;
      }

      if (appState.snapshot && appState.snapshot.status === 'closed') {
        appState.terminalStop = true;
        appState.wsStatus = 'closed';
        updateConnectionIndicator();
        return;
      }

      if (appState.pendingMove) {
        rollbackPendingMove();
      }

      scheduleReconnect();
    };
  }

  function scheduleReconnect() {
    if (appState.intentionalLeave || appState.terminalStop || !appState.roomCode) return;
    if (appState.reconnectTimer) return;

    const idx = Math.min(appState.reconnectAttempt, RECONNECT_DELAYS_MS.length - 1);
    const delay = RECONNECT_DELAYS_MS[idx];
    appState.reconnectAttempt += 1;
    appState.wsStatus = 'reconnecting';
    updateConnectionIndicator();

    appState.reconnectTimer = setTimeout(() => {
      appState.reconnectTimer = null;
      connectWebSocket();
    }, delay);
  }

  function handleServerState(snapshot) {
    if (appState.pendingMove) {
      const p = appState.pendingMove;
      const snapGame = normalizeGameKind(snapshot.game);
      const pendingGame = normalizeGameKind(p.game);
      const matched =
        snapGame === pendingGame &&
        snapshot.last_move &&
        snapshot.last_move.col === p.col &&
        snapshot.last_move.row === p.row &&
        snapshot.last_move.disc === p.disc &&
        snapshot.move_count === p.expectedMoveCount + 1;

      if (matched) {
        appState.pendingMove = null;
      } else {
        // Server diverged (e.g., reconnect / opponent played / round reset)
        rollbackPendingMove();
      }
    }

    appState.snapshot = snapshot;
    if (snapshot.status === 'closed') {
      appState.terminalStop = true;
    }

    renderGameState(snapshot);
  }

  function handleServerError(code, message) {
    if (code === 'room_not_found') {
      appState.terminalStop = true;
      showLobbyView('Room not found. Please check the code.');
      return;
    }
    if (code === 'room_full') {
      appState.terminalStop = true;
      showLobbyView('That room is already full.');
      return;
    }
    if (code === 'session_closed') {
      appState.terminalStop = true;
      saveActiveRoom(null);
      if (!appState.snapshot) {
        showLobbyView('That game session has already ended.');
      } else {
        els.closedTitle.textContent = 'Session Ended';
        els.closedMessage.textContent = message || 'This game session has ended.';
        els.closedModal.hidden = false;
      }
      return;
    }

    // Gameplay validation error (stale_move, not_your_turn, column_full, invalid_move, wrong_game, game_not_active)
    rollbackPendingMove();
  }

  // =========================================================================
  // HTTP API Calls
  // =========================================================================

  async function createRoomAndEnter() {
    if (appState.lobbyBusy) return;
    setLobbyError('');
    setLobbyBusy(true);
    const chosenGame = normalizeGameKind(appState.selectedGame);
    try {
      const res = await fetch('/api/rooms', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ game: chosenGame }),
      });
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = await res.json();
      const code = normalizeCode(data.code);
      if (!code) {
        throw new Error('Invalid room code returned');
      }
      const roomGame = normalizeGameKind(data.game || chosenGame);
      setLobbyBusy(false);
      enterGameRoom(code, roomGame);
    } catch (_) {
      setLobbyBusy(false);
      setLobbyError('Could not create a room. Check your connection and try again.');
    }
  }

  async function validateAndJoinRoom(rawCode, { silentFallback = false } = {}) {
    const code = normalizeCode(rawCode);
    if (!code) {
      if (silentFallback) {
        saveActiveRoom(null);
        showLobbyView();
      } else {
        setLobbyError('Enter a valid 6-character code (no 0, 1, I, or O).');
        els.joinCodeInput.focus();
      }
      return;
    }

    if (appState.lobbyBusy) return;
    setLobbyError('');
    setLobbyBusy(true);

    try {
      const res = await fetch(
        `/api/rooms/${encodeURIComponent(code)}?token=${encodeURIComponent(appState.token)}`
      );
      if (res.status === 400) {
        setLobbyBusy(false);
        if (silentFallback) {
          saveActiveRoom(null);
          showLobbyView();
        } else {
          setLobbyError('Invalid room code format.');
        }
        return;
      }
      if (res.status === 404) {
        setLobbyBusy(false);
        if (silentFallback) {
          saveActiveRoom(null);
          showLobbyView();
        } else {
          setLobbyError(`Room ${code} was not found.`);
        }
        return;
      }
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }

      const data = await res.json();
      setLobbyBusy(false);

      if (!data.exists) {
        if (silentFallback) {
          saveActiveRoom(null);
          showLobbyView();
        } else {
          setLobbyError(`Room ${code} was not found.`);
        }
        return;
      }

      if (!data.joinable) {
        if (silentFallback) {
          saveActiveRoom(null);
          showLobbyView();
        } else if (data.status === 'closed') {
          setLobbyError(`Session ${code} has already ended.`);
        } else {
          setLobbyError(`Room ${code} is already full.`);
        }
        return;
      }

      enterGameRoom(code, normalizeGameKind(data.game));
    } catch (_) {
      setLobbyBusy(false);
      if (silentFallback) {
        // Still attempt direct WS resume if offline check flaked briefly
        enterGameRoom(code, 'connect4');
      } else {
        setLobbyError('Network error while checking room. Please try again.');
      }
    }
  }

  // =========================================================================
  // Clipboard & Share Helpers
  // =========================================================================

  async function copyText(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      try {
        await navigator.clipboard.writeText(text);
        return true;
      } catch (_) {
        // Fallback below
      }
    }

    try {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.setAttribute('readonly', '');
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand('copy');
      document.body.removeChild(ta);
      return ok;
    } catch (_) {
      return false;
    }
  }

  async function handleCopyRoomCode() {
    const code = appState.snapshot?.code || appState.roomCode;
    if (!code) return;
    await copyText(code);

    clearTimeout(appState.copyResetTimer);
    els.btnCopyCode.textContent = 'Copied!';
    els.roomCodeText.textContent = 'COPIED';
    appState.copyResetTimer = setTimeout(() => {
      els.btnCopyCode.textContent = 'Copy Code';
      els.roomCodeText.textContent = code;
    }, 1700);
  }

  async function handleShareRoomLink() {
    const code = appState.snapshot?.code || appState.roomCode;
    if (!code) return;
    const shareUrl = `${window.location.origin}/?join=${encodeURIComponent(code)}`;
    const gameLabel =
      normalizeGameKind(appState.snapshot?.game || appState.activeGame) === 'othello'
        ? 'Othello'
        : 'Connect 4';

    if (typeof navigator.share === 'function') {
      try {
        await navigator.share({
          title: 'Connekt4',
          text: `Join my ${gameLabel} game on Connekt4! Code: ${code}`,
          url: shareUrl,
        });
        return;
      } catch (err) {
        if (err && err.name === 'AbortError') return;
      }
    }

    await copyText(shareUrl);
    clearTimeout(appState.shareResetTimer);
    els.btnShareLink.textContent = 'Link Copied!';
    appState.shareResetTimer = setTimeout(() => {
      els.btnShareLink.textContent = 'Share Link';
    }, 1800);
  }

  function exitCurrentSession() {
    if (appState.ws && appState.ws.readyState === WebSocket.OPEN) {
      sendWsJson({ type: 'exit' });
    }
    showLobbyView();
  }

  // =========================================================================
  // Pointer, Touch & Keyboard Listeners
  // =========================================================================

  function colFromClientX(clientX) {
    const rect = els.columnsLayer.getBoundingClientRect();
    if (!rect.width) return 3;
    const ratio = (clientX - rect.left) / rect.width;
    const col = Math.floor(ratio * COLS);
    return Math.max(0, Math.min(COLS - 1, col));
  }

  function isPointerInBoardBounds(clientX, clientY) {
    const rect = els.boardFrame.getBoundingClientRect();
    return (
      clientX >= rect.left - 24 &&
      clientX <= rect.right + 24 &&
      clientY >= rect.top - 72 &&
      clientY <= rect.bottom + 56
    );
  }

  function moveOthelloFocus(key) {
    if (!canPlayerAct() || appState.activeGame !== 'othello' || !els.othelloGrid) return;

    const validCells = [];
    for (let r = 0; r < OTHELLO_SIZE; r += 1) {
      for (let c = 0; c < OTHELLO_SIZE; c += 1) {
        const btn = appState.othelloCells[r]?.[c];
        if (btn && !btn.disabled) {
          validCells.push({ r, c, btn });
        }
      }
    }
    if (validCells.length === 0) return;

    const activeCell = document.activeElement?.closest?.('.othello-cell');
    if (!activeCell || !els.othelloGrid.contains(activeCell)) {
      const sorted = validCells.slice().sort((a, b) => {
        const da = Math.abs(a.r - 3.5) + Math.abs(a.c - 3.5);
        const db = Math.abs(b.r - 3.5) + Math.abs(b.c - 3.5);
        return da - db;
      });
      sorted[0].btn.focus();
      return;
    }

    const curR = Number(activeCell.dataset.row);
    const curC = Number(activeCell.dataset.col);
    const dirMap = {
      ArrowUp: [-1, 0],
      ArrowDown: [1, 0],
      ArrowLeft: [0, -1],
      ArrowRight: [0, 1],
    };
    const dir = dirMap[key];
    if (!dir) return;

    const [dr, dc] = dir;
    const candidates = validCells.filter(({ r, c }) => {
      if (r === curR && c === curC) return false;
      return (r - curR) * dr + (c - curC) * dc > 0;
    });

    if (candidates.length > 0) {
      candidates.sort((a, b) => {
        const priA = (a.r - curR) * dr + (a.c - curC) * dc;
        const priB = (b.r - curR) * dr + (b.c - curC) * dc;
        const perpA = dr !== 0 ? Math.abs(a.c - curC) : Math.abs(a.r - curR);
        const perpB = dr !== 0 ? Math.abs(b.c - curC) : Math.abs(b.r - curR);
        const scoreA = priA + perpA * 2;
        const scoreB = priB + perpB * 2;
        return scoreA - scoreB || priA - priB;
      });
      candidates[0].btn.focus();
      return;
    }

    const idx = validCells.findIndex((item) => item.r === curR && item.c === curC);
    const step = dr > 0 || dc > 0 ? 1 : -1;
    const nextIdx = (idx + step + validCells.length) % validCells.length;
    validCells[nextIdx].btn.focus();
  }

  function bindBoardInteractions() {
    els.columnsLayer.addEventListener('pointerdown', (e) => {
      if (appState.activeGame !== 'connect4') return;
      if (e.pointerType === 'mouse' && e.button !== 0) return;
      if (!canPlayerAct()) return;

      const col = colFromClientX(e.clientX);
      if (e.pointerType !== 'mouse') {
        appState.activeTouchPointerId = e.pointerId;
        appState.touchPreviewCol = col;
        try {
          els.columnsLayer.setPointerCapture(e.pointerId);
        } catch (_) {
          // Ignore
        }
      }
      updatePreviewPuck(col);
    });

    els.columnsLayer.addEventListener('pointermove', (e) => {
      if (appState.activeGame !== 'connect4') return;
      if (e.pointerType === 'mouse') {
        appState.isHoveringBoard = true;
        const col = colFromClientX(e.clientX);
        updatePreviewPuck(col);
        return;
      }

      if (appState.activeTouchPointerId !== e.pointerId) return;
      if (!isPointerInBoardBounds(e.clientX, e.clientY)) {
        appState.touchPreviewCol = null;
        els.colZones.forEach((z) => z.classList.remove('is-hovered'));
        els.previewPuck.classList.add('is-dimmed');
        return;
      }

      const col = colFromClientX(e.clientX);
      appState.touchPreviewCol = col;
      updatePreviewPuck(col);
    });

    els.columnsLayer.addEventListener('pointerup', (e) => {
      if (appState.activeGame !== 'connect4') return;
      if (e.pointerType === 'mouse') {
        if (e.button !== 0) return;
        if (isPointerInBoardBounds(e.clientX, e.clientY)) {
          attemptDrop(colFromClientX(e.clientX));
        }
        return;
      }

      if (appState.activeTouchPointerId !== e.pointerId) return;
      appState.activeTouchPointerId = null;
      const dropCol = isPointerInBoardBounds(e.clientX, e.clientY)
        ? colFromClientX(e.clientX)
        : null;
      appState.touchPreviewCol = null;

      if (dropCol !== null) {
        attemptDrop(dropCol);
      } else {
        updatePreviewPuck();
      }
    });

    els.columnsLayer.addEventListener('pointercancel', (e) => {
      if (appState.activeTouchPointerId === e.pointerId) {
        appState.activeTouchPointerId = null;
        appState.touchPreviewCol = null;
        updatePreviewPuck();
      }
    });

    els.columnsLayer.addEventListener('pointerleave', (e) => {
      if (e.pointerType === 'mouse') {
        appState.isHoveringBoard = false;
        updatePreviewPuck();
      }
    });

    // Keyboard activation when a column button is focused
    els.columnsLayer.addEventListener('click', (e) => {
      if (appState.activeGame !== 'connect4') return;
      if (e.detail !== 0) return; // Pointer clicks already handled on pointerup
      const btn = e.target.closest('.col-zone');
      if (!btn) return;
      const col = Number(btn.dataset.col);
      if (Number.isInteger(col)) {
        updatePreviewPuck(col);
        attemptDrop(col);
      }
    });

    els.columnsLayer.addEventListener('focusin', (e) => {
      if (appState.activeGame !== 'connect4') return;
      const btn = e.target.closest('.col-zone');
      if (!btn) return;
      const col = Number(btn.dataset.col);
      if (Number.isInteger(col)) {
        updatePreviewPuck(col);
      }
    });

    if (els.othelloGrid) {
      els.othelloGrid.addEventListener('click', (e) => {
        if (appState.activeGame !== 'othello' || !canPlayerAct()) return;
        const cellBtn = e.target.closest('.othello-cell');
        if (!cellBtn || cellBtn.disabled) return;
        const row = Number(cellBtn.dataset.row);
        const col = Number(cellBtn.dataset.col);
        if (Number.isInteger(row) && Number.isInteger(col)) {
          attemptPlace(row, col);
        }
      });
    }

    document.addEventListener('keydown', (e) => {
      if (els.viewGame.hidden) return;
      if (!els.waitingCard.hidden || !els.closedModal.hidden) return;

      if (appState.activeGame === 'othello') {
        if (
          e.key === 'ArrowUp' ||
          e.key === 'ArrowDown' ||
          e.key === 'ArrowLeft' ||
          e.key === 'ArrowRight'
        ) {
          e.preventDefault();
          moveOthelloFocus(e.key);
        }
        return;
      }

      if (e.key >= '1' && e.key <= '7') {
        e.preventDefault();
        const col = Number(e.key) - 1;
        updatePreviewPuck(col);
        attemptDrop(col);
        return;
      }

      if (e.key === 'ArrowLeft') {
        e.preventDefault();
        updatePreviewPuck(Math.max(0, appState.previewCol - 1));
        return;
      }

      if (e.key === 'ArrowRight') {
        e.preventDefault();
        updatePreviewPuck(Math.min(COLS - 1, appState.previewCol + 1));
        return;
      }

      if (e.key === 'Enter' || e.key === ' ') {
        const target = e.target;
        if (target && target.closest('#gameover-bar, .game-header, .col-zone')) {
          return; // Native button handles Enter/Space
        }
        if (canPlayerAct()) {
          e.preventDefault();
          attemptDrop(appState.previewCol);
        }
      }
    });
  }

  function bindUiEvents() {
    els.nameForm.addEventListener('submit', (e) => {
      e.preventDefault();
      const cleaned = sanitizeNameClient(els.nameInput.value);
      if (!cleaned) {
        els.nameHint.textContent = 'Please enter a name to continue.';
        els.nameHint.classList.add('is-error');
        els.nameInput.focus();
        return;
      }

      appState.playerName = cleaned;
      appState.editingNameFromLobby = false;
      saveStoredName(cleaned);

      if (appState.pendingJoinCode) {
        const joinCode = appState.pendingJoinCode;
        appState.pendingJoinCode = null;
        updatePendingJoinBanner();
        showView('lobby');
        els.joinCodeInput.value = joinCode;
        validateAndJoinRoom(joinCode);
      } else {
        showLobbyView();
      }
    });

    els.nameInput.addEventListener('input', () => {
      if (els.nameHint.classList.contains('is-error')) {
        els.nameHint.textContent = 'Up to 16 characters, shown to your partner.';
        els.nameHint.classList.remove('is-error');
      }
    });

    els.btnEditName.addEventListener('click', () => {
      showNameView({ fromEdit: true });
    });

    if (els.gamePicker) {
      els.gamePicker.addEventListener('click', (e) => {
        if (appState.lobbyBusy) return;
        const card = e.target.closest('.game-pick-card');
        if (!card || !card.dataset.game) return;
        selectLobbyGame(card.dataset.game);
      });

      els.gamePicker.addEventListener('keydown', (e) => {
        if (appState.lobbyBusy) return;
        if (
          e.key === 'ArrowLeft' ||
          e.key === 'ArrowRight' ||
          e.key === 'ArrowUp' ||
          e.key === 'ArrowDown'
        ) {
          e.preventDefault();
          const nextGame = appState.selectedGame === 'othello' ? 'connect4' : 'othello';
          selectLobbyGame(nextGame, { focusCard: true });
        }
      });
    }

    els.btnCreateGame.addEventListener('click', () => {
      createRoomAndEnter();
    });

    els.joinCodeInput.addEventListener('input', () => {
      const cleaned = els.joinCodeInput.value
        .toUpperCase()
        .replace(/[^A-Z0-9]/g, '')
        .slice(0, 6);
      if (els.joinCodeInput.value !== cleaned) {
        els.joinCodeInput.value = cleaned;
      }
      if (!els.lobbyError.hidden) {
        setLobbyError('');
      }
    });

    els.joinForm.addEventListener('submit', (e) => {
      e.preventDefault();
      validateAndJoinRoom(els.joinCodeInput.value);
    });

    els.roomCodeChip.addEventListener('click', handleCopyRoomCode);
    els.btnCopyCode.addEventListener('click', handleCopyRoomCode);
    els.btnShareLink.addEventListener('click', handleShareRoomLink);

    els.btnCancelWait.addEventListener('click', exitCurrentSession);
    els.btnExitTop.addEventListener('click', exitCurrentSession);
    els.btnExitGame.addEventListener('click', exitCurrentSession);
    els.btnBackLobby.addEventListener('click', () => showLobbyView());

    els.btnPlayAgain.addEventListener('click', () => {
      if (!appState.snapshot || !isGameFinishedStatus(appState.snapshot.status)) return;
      els.btnPlayAgain.disabled = true;
      sendWsJson({ type: 'play_again' });
    });

    const handleAppWake = () => {
      if (els.viewGame.hidden || appState.intentionalLeave || appState.terminalStop) return;
      if (!appState.roomCode) return;
      if (appState.snapshot && appState.snapshot.status === 'closed') return;

      const ws = appState.ws;
      if (!ws || ws.readyState === WebSocket.CLOSED || ws.readyState === WebSocket.CLOSING) {
        if (appState.reconnectTimer) {
          clearTimeout(appState.reconnectTimer);
          appState.reconnectTimer = null;
        }
        appState.reconnectAttempt = 0;
        connectWebSocket();
      } else if (ws.readyState === WebSocket.OPEN) {
        sendHeartbeatPing();
        sendWsJson({ type: 'sync' });
      }
    };

    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') handleAppWake();
    });
    window.addEventListener('pageshow', handleAppWake);
    window.addEventListener('online', handleAppWake);
  }

  function registerServiceWorker() {
    if ('serviceWorker' in navigator) {
      window.addEventListener('load', () => {
        navigator.serviceWorker.register('/sw.js').catch(() => {});
      });
    }
  }

  function init() {
    initOthelloGrid();
    syncLobbyGamePicker();
    bindUiEvents();
    bindBoardInteractions();
    registerServiceWorker();

    // Parse optional ?join=XXXXXX deep link
    const params = new URLSearchParams(window.location.search);
    const rawJoin = params.get('join');
    let invalidDeepLink = false;

    if (rawJoin !== null) {
      const cleanUrl = window.location.pathname + window.location.hash;
      window.history.replaceState(null, '', cleanUrl || '/');

      const normalized = normalizeCode(rawJoin);
      if (normalized) {
        appState.pendingJoinCode = normalized;
        els.joinCodeInput.value = normalized;
      } else {
        invalidDeepLink = true;
      }
    }

    if (!appState.playerName) {
      showNameView();
      return;
    }

    showView('lobby');

    if (invalidDeepLink) {
      setLobbyError('Invalid invite code in link.');
      return;
    }

    if (appState.pendingJoinCode) {
      const joinCode = appState.pendingJoinCode;
      appState.pendingJoinCode = null;
      validateAndJoinRoom(joinCode);
      return;
    }

    const resumeCode = loadActiveRoom();
    if (resumeCode) {
      validateAndJoinRoom(resumeCode, { silentFallback: true });
    }
  }

  init();
})();
