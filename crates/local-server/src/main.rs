use std::collections::HashMap;
use std::fmt::Write as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use game_core::{
    generate_code_from_bytes, normalize_code, ClientMsg, Disc, ErrorCode, GameError, GameKind,
    GameStatus, RoomState, ServerMsg, CODE_LEN,
};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tower_http::services::{ServeDir, ServeFile};

struct LiveSeat {
    conn_id: u64,
    tx: mpsc::UnboundedSender<Message>,
}

struct LiveRoom {
    state: RoomState,
    red_conn: Option<LiveSeat>,
    yellow_conn: Option<LiveSeat>,
}

impl LiveRoom {
    fn new(state: RoomState) -> Self {
        Self {
            state,
            red_conn: None,
            yellow_conn: None,
        }
    }

    fn seat_conn(&self, seat: Disc) -> Option<&LiveSeat> {
        match seat {
            Disc::Red => self.red_conn.as_ref(),
            Disc::Yellow => self.yellow_conn.as_ref(),
        }
    }

    fn seat_conn_mut(&mut self, seat: Disc) -> &mut Option<LiveSeat> {
        match seat {
            Disc::Red => &mut self.red_conn,
            Disc::Yellow => &mut self.yellow_conn,
        }
    }

    fn replace_seat_conn(
        &mut self,
        seat: Disc,
        conn_id: u64,
        tx: mpsc::UnboundedSender<Message>,
    ) -> Option<LiveSeat> {
        let slot = self.seat_conn_mut(seat);
        let prev = slot.take();
        *slot = Some(LiveSeat { conn_id, tx });
        prev
    }

    fn clear_if_conn(&mut self, seat: Disc, conn_id: u64) -> bool {
        if self.seat_conn(seat).is_some_and(|live| live.conn_id == conn_id) {
            *self.seat_conn_mut(seat) = None;
            true
        } else {
            false
        }
    }

    fn send_to_seat(&self, seat: Disc, msg: &ServerMsg) {
        if let Some(live) = self.seat_conn(seat) {
            if let Ok(json) = msg.to_json() {
                let _ = live.tx.send(Message::Text(json.into()));
            }
        }
    }

    fn broadcast_state(&self) {
        for seat in [Disc::Red, Disc::Yellow] {
            if let Some(live) = self.seat_conn(seat) {
                let msg = ServerMsg::State {
                    snapshot: self.state.snapshot(seat),
                };
                if let Ok(json) = msg.to_json() {
                    let _ = live.tx.send(Message::Text(json.into()));
                }
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct AppState {
    rooms: Arc<Mutex<HashMap<String, LiveRoom>>>,
}

#[derive(Serialize)]
struct HealthResp {
    ok: bool,
}

#[derive(Deserialize, Default)]
struct CreateRoomReq {
    #[serde(default)]
    game: GameKind,
}

#[derive(Serialize)]
struct CreateRoomResp {
    code: String,
    game: GameKind,
}

#[derive(Serialize)]
struct RoomStatusResp {
    exists: bool,
    joinable: bool,
    status: GameStatus,
    game: GameKind,
}

#[derive(Serialize)]
struct ApiErrorResp {
    error: &'static str,
}

#[derive(Deserialize, Default)]
struct RoomInfoQuery {
    token: Option<String>,
}

#[derive(Deserialize, Default)]
struct WsQuery {
    #[serde(default)]
    token: String,
    #[serde(default)]
    name: String,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn random_room_code() -> String {
    let mut buf = [0u8; CODE_LEN];
    getrandom::getrandom(&mut buf).expect("getrandom failed");
    generate_code_from_bytes(buf)
}

fn random_fallback_token() -> String {
    let mut buf = [0u8; 16];
    getrandom::getrandom(&mut buf).expect("getrandom failed");
    let mut hex = String::with_capacity(32);
    for b in buf {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn resolve_web_dir() -> PathBuf {
    if let Ok(val) = std::env::var("WEB_DIR") {
        if !val.trim().is_empty() {
            return PathBuf::from(val);
        }
    }
    let local = PathBuf::from("web");
    if local.is_dir() {
        return local;
    }
    let workspace = PathBuf::from("../../web");
    if workspace.is_dir() {
        return workspace;
    }
    local
}

fn truncate_close_reason(s: &str) -> &str {
    if s.len() <= 123 {
        return s;
    }
    let mut end = 123;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

async fn health_handler() -> Json<HealthResp> {
    Json(HealthResp { ok: true })
}

async fn create_room_handler(State(state): State<AppState>, body: Bytes) -> Response {
    let game = if body.iter().all(|b| b.is_ascii_whitespace()) {
        GameKind::Connect4
    } else {
        match serde_json::from_slice::<CreateRoomReq>(&body) {
            Ok(req) => req.game,
            Err(_) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(ApiErrorResp {
                        error: "invalid_request",
                    }),
                )
                    .into_response();
            }
        }
    };

    let mut rooms = state.rooms.lock().expect("rooms lock poisoned");
    let now = now_ms();
    let code = loop {
        let candidate = random_room_code();
        if !rooms.contains_key(&candidate) {
            break candidate;
        }
    };
    rooms.insert(
        code.clone(),
        LiveRoom::new(RoomState::create_with_game(code.clone(), game, now)),
    );
    (StatusCode::CREATED, Json(CreateRoomResp { code, game })).into_response()
}

async fn get_room_handler(
    State(state): State<AppState>,
    AxumPath(raw_code): AxumPath<String>,
    Query(query): Query<RoomInfoQuery>,
) -> Response {
    let Some(code) = normalize_code(&raw_code) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorResp {
                error: "invalid_code",
            }),
        )
            .into_response();
    };

    let rooms = state.rooms.lock().expect("rooms lock poisoned");
    let Some(room) = rooms.get(&code) else {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiErrorResp {
                error: "room_not_found",
            }),
        )
            .into_response();
    };

    if !room.state.created {
        return (
            StatusCode::NOT_FOUND,
            Json(ApiErrorResp {
                error: "room_not_found",
            }),
        )
            .into_response();
    }

    let joinable = room.state.is_joinable(query.token.as_deref());
    (
        StatusCode::OK,
        Json(RoomStatusResp {
            exists: true,
            joinable,
            status: room.state.status,
            game: room.state.game,
        }),
    )
        .into_response()
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    AxumPath(raw_code): AxumPath<String>,
    Query(query): Query<WsQuery>,
) -> Response {
    ws.on_upgrade(move |socket| handle_ws(socket, state, raw_code, query))
}

async fn send_error_and_close(socket: &mut WebSocket, err: GameError) {
    let close_code = match err.code {
        ErrorCode::RoomNotFound => 4004,
        ErrorCode::RoomFull => 4009,
        ErrorCode::SessionClosed => 4010,
        _ => 4000,
    };
    let reason = truncate_close_reason(&err.message).to_string();
    let msg = err.into_server_msg();
    if let Ok(json) = msg.to_json() {
        let _ = socket.send(Message::Text(json.into())).await;
    }
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: close_code,
            reason: reason.into(),
        })))
        .await;
}

async fn handle_ws(mut socket: WebSocket, state: AppState, raw_code: String, query: WsQuery) {
    let Some(code) = normalize_code(&raw_code) else {
        send_error_and_close(
            &mut socket,
            GameError::new(ErrorCode::RoomNotFound, "Room not found"),
        )
        .await;
        return;
    };

    let token = if query.token.trim().is_empty() {
        random_fallback_token()
    } else {
        query.token
    };

    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

    let join_outcome: Result<(Disc, u64, Option<LiveSeat>), GameError> = {
        let mut rooms = state.rooms.lock().expect("rooms lock poisoned");
        let now = now_ms();
        match rooms.get_mut(&code) {
            None => Err(GameError::new(ErrorCode::RoomNotFound, "Room not found")),
            Some(room) => match room.state.join_or_reconnect(&token, &query.name, now) {
                Ok(seat) => {
                    let conn_id = room.state.allocate_conn_id();
                    let old_conn = room.replace_seat_conn(seat, conn_id, tx.clone());
                    room.broadcast_state();
                    Ok((seat, conn_id, old_conn))
                }
                Err(e) => Err(e),
            },
        }
    };

    let (seat, conn_id, old_conn) = match join_outcome {
        Ok(res) => res,
        Err(err) => {
            send_error_and_close(&mut socket, err).await;
            return;
        }
    };

    if let Some(old) = old_conn {
        let _ = old.tx.send(Message::Close(Some(CloseFrame {
            code: 4000,
            reason: "Replaced by newer connection".into(),
        })));
        drop(old.tx);
    }

    loop {
        tokio::select! {
            biased;
            outbound = rx.recv() => {
                match outbound {
                    Some(msg) => {
                        let is_close = matches!(msg, Message::Close(_));
                        if socket.send(msg).await.is_err() || is_close {
                            break;
                        }
                    }
                    None => break,
                }
            }
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if text.as_str() == "ping" {
                            let _ = tx.send(Message::Text("pong".into()));
                            continue;
                        }

                        match ClientMsg::from_json(text.as_str()) {
                            Err(err) => {
                                if let Ok(json) = err.into_server_msg().to_json() {
                                    let _ = tx.send(Message::Text(json.into()));
                                }
                            }
                            Ok(client_msg) => {
                                handle_client_msg(&state, &code, seat, conn_id, &tx, client_msg);
                            }
                        }
                    }
                    Some(Ok(Message::Binary(_))) => {
                        let err = GameError::new(
                            ErrorCode::InvalidMessage,
                            "Binary messages are not supported",
                        );
                        if let Ok(json) = err.into_server_msg().to_json() {
                            let _ = tx.send(Message::Text(json.into()));
                        }
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                }
            }
        }
    }

    let mut rooms = state.rooms.lock().expect("rooms lock poisoned");
    if let Some(room) = rooms.get_mut(&code) {
        if room.clear_if_conn(seat, conn_id) {
            room.state.set_connected(seat, false, now_ms());
            room.broadcast_state();
        }
    }
}

fn handle_client_msg(
    state: &AppState,
    code: &str,
    seat: Disc,
    conn_id: u64,
    tx: &mpsc::UnboundedSender<Message>,
    msg: ClientMsg,
) {
    let mut rooms = state.rooms.lock().expect("rooms lock poisoned");
    let Some(room) = rooms.get_mut(code) else {
        return;
    };
    let now = now_ms();

    match msg {
        ClientMsg::Sync => {
            let snap_msg = ServerMsg::State {
                snapshot: room.state.snapshot(seat),
            };
            if let Ok(json) = snap_msg.to_json() {
                let _ = tx.send(Message::Text(json.into()));
            }
        }
        ClientMsg::Drop {
            col,
            expected_move_count,
        } => match room.state.apply_drop(seat, col, expected_move_count, now) {
            Ok(()) => {
                room.broadcast_state();
            }
            Err(err) => {
                let code_kind = err.code;
                room.send_to_seat(seat, &err.into_server_msg());
                if matches!(
                    code_kind,
                    ErrorCode::StaleMove
                        | ErrorCode::NotYourTurn
                        | ErrorCode::WrongGame
                        | ErrorCode::InvalidMove
                ) {
                    let fresh = ServerMsg::State {
                        snapshot: room.state.snapshot(seat),
                    };
                    room.send_to_seat(seat, &fresh);
                }
            }
        },
        ClientMsg::Place {
            row,
            col,
            expected_move_count,
        } => match room
            .state
            .apply_place(seat, row, col, expected_move_count, now)
        {
            Ok(()) => {
                room.broadcast_state();
            }
            Err(err) => {
                let code_kind = err.code;
                room.send_to_seat(seat, &err.into_server_msg());
                if matches!(
                    code_kind,
                    ErrorCode::StaleMove
                        | ErrorCode::NotYourTurn
                        | ErrorCode::WrongGame
                        | ErrorCode::InvalidMove
                ) {
                    let fresh = ServerMsg::State {
                        snapshot: room.state.snapshot(seat),
                    };
                    room.send_to_seat(seat, &fresh);
                }
            }
        },
        ClientMsg::PlayAgain => match room.state.request_rematch(seat, now) {
            Ok(()) => {
                room.broadcast_state();
            }
            Err(err) => {
                room.send_to_seat(seat, &err.into_server_msg());
            }
        },
        ClientMsg::Exit => {
            room.state.leave_session(seat, now);
            room.broadcast_state();
            room.clear_if_conn(seat, conn_id);
            let _ = tx.send(Message::Close(Some(CloseFrame {
                code: 1000,
                reason: "Session closed".into(),
            })));
        }
    }
}

async fn cache_control_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let mut res = next.run(req).await;
    if path == "/sw.js" || path == "/index.html" || path == "/" {
        res.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        );
    } else if !path.starts_with("/api/") && !path.starts_with("/ws/") {
        let is_html = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.starts_with("text/html"));
        if is_html {
            res.headers_mut().insert(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache"),
            );
        }
    }
    res
}

pub fn build_router(state: AppState, web_dir: &Path) -> Router {
    let static_service =
        ServeDir::new(web_dir).fallback(ServeFile::new(web_dir.join("index.html")));

    Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/rooms", post(create_room_handler))
        .route("/api/rooms/{code}", get(get_room_handler))
        .route("/ws/{code}", get(ws_handler))
        .fallback_service(static_service)
        .layer(middleware::from_fn(cache_control_middleware))
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8787);
    let web_dir = resolve_web_dir();
    let state = AppState::default();
    let app = build_router(state, &web_dir);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    println!(
        "Connekt4 local-server listening on http://{} (web_dir={})",
        addr,
        web_dir.display()
    );
    axum::serve(listener, app)
        .await
        .expect("axum server error");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use futures_util::{SinkExt, StreamExt};
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::Message as TsMessage;
    use tower::ServiceExt;

    fn temp_web_dir(name: &str) -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!("connekt4_test_{name}_{}", random_fallback_token()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><html><body>Connekt4</body></html>")
            .unwrap();
        std::fs::write(dir.join("sw.js"), "self.addEventListener('fetch', () => {});").unwrap();
        std::fs::write(dir.join("app.js"), "console.log('app');").unwrap();
        dir
    }

    async fn json_body(res: Response) -> Value {
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn spawn_test_server() -> (SocketAddr, PathBuf) {
        let web_dir = temp_web_dir("ws");
        let app = build_router(AppState::default(), &web_dir);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (addr, web_dir)
    }

    async fn recv_server_msg<S>(ws: &mut S) -> ServerMsg
    where
        S: StreamExt<Item = Result<TsMessage, tokio_tungstenite::tungstenite::Error>> + Unpin,
    {
        loop {
            let msg = ws.next().await.expect("ws stream ended").unwrap();
            if let TsMessage::Text(txt) = msg {
                return serde_json::from_str(txt.as_str()).unwrap();
            }
        }
    }

    #[tokio::test]
    async fn http_health_create_lookup_and_static_cache_headers() {
        let web_dir = temp_web_dir("http");
        let app = build_router(AppState::default(), &web_dir);

        // Health
        let res = app
            .clone()
            .oneshot(Request::get("/api/health").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(json_body(res).await, serde_json::json!({ "ok": true }));

        // Invalid code -> 400
        let res = app
            .clone()
            .oneshot(Request::get("/api/rooms/01IO").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            json_body(res).await,
            serde_json::json!({ "error": "invalid_code" })
        );

        // Nonexistent valid code -> 404
        let res = app
            .clone()
            .oneshot(
                Request::get("/api/rooms/ABCDEF")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            json_body(res).await,
            serde_json::json!({ "error": "room_not_found" })
        );

        // Create room (default Connect 4) -> 201
        let res = app
            .clone()
            .oneshot(Request::post("/api/rooms").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let created = json_body(res).await;
        assert_eq!(created["game"], "connect4");
        let code = created["code"].as_str().unwrap().to_string();
        assert_eq!(normalize_code(&code), Some(code.clone()));

        // Invalid POST /api/rooms body -> 400
        let res = app
            .clone()
            .oneshot(
                Request::post("/api/rooms")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"game":"invalid"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            json_body(res).await,
            serde_json::json!({ "error": "invalid_request" })
        );

        // Lookup created room with lowercase+dash format
        let lower_dashed = format!("{}-{}", code[..3].to_lowercase(), code[3..].to_lowercase());
        let res = app
            .clone()
            .oneshot(
                Request::get(format!("/api/rooms/{lower_dashed}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            json_body(res).await,
            serde_json::json!({
                "exists": true,
                "joinable": true,
                "status": "waiting",
                "game": "connect4"
            })
        );

        // Cache-Control: no-cache on /sw.js, /index.html, /, and SPA fallback
        for path in ["/sw.js", "/index.html", "/", "/SOME42"] {
            let res = app
                .clone()
                .oneshot(Request::get(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK, "failed path {path}");
            assert_eq!(
                res.headers()
                    .get(header::CACHE_CONTROL)
                    .and_then(|v| v.to_str().ok()),
                Some("no-cache"),
                "missing no-cache for {path}"
            );
        }

        // Normal asset /app.js should not have no-cache injected
        let res = app
            .clone()
            .oneshot(Request::get("/app.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_ne!(
            res.headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache")
        );

        let _ = std::fs::remove_dir_all(web_dir);
    }

    #[tokio::test]
    async fn ws_missing_room_returns_4004_and_error_json() {
        let (addr, web_dir) = spawn_test_server().await;
        let url = format!("ws://{addr}/ws/ABCDEF?token=t1&name=Alice");
        let (mut ws, _) = connect_async(&url).await.unwrap();

        let msg = recv_server_msg(&mut ws).await;
        match msg {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::RoomNotFound),
            other => panic!("expected Error, got {other:?}"),
        }

        let close_msg = ws.next().await.unwrap().unwrap();
        match close_msg {
            TsMessage::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4004),
            other => panic!("expected close 4004, got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(web_dir);
    }

    #[tokio::test]
    async fn ws_gameplay_ping_stale_replace_rematch_and_exit_close() {
        let web_dir = temp_web_dir("ws_full");
        let state = AppState::default();
        let app = build_router(state.clone(), &web_dir);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let created = build_router(state.clone(), &web_dir)
            .oneshot(Request::post("/api/rooms").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let code = json_body(created).await["code"]
            .as_str()
            .unwrap()
            .to_string();

        // Player 1 joins (Red)
        let (mut ws1, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t1&name=Alice"))
            .await
            .unwrap();
        match recv_server_msg(&mut ws1).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.you, Disc::Red);
                assert_eq!(snapshot.status, GameStatus::Waiting);
            }
            other => panic!("expected State, got {other:?}"),
        }

        // Plain text ping -> pong
        ws1.send(TsMessage::Text("ping".into())).await.unwrap();
        let pong = ws1.next().await.unwrap().unwrap();
        assert_eq!(pong, TsMessage::Text("pong".into()));

        // Player 2 joins (Yellow)
        let (mut ws2, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t2&name=Bob"))
            .await
            .unwrap();
        match (recv_server_msg(&mut ws1).await, recv_server_msg(&mut ws2).await) {
            (ServerMsg::State { snapshot: a }, ServerMsg::State { snapshot: b }) => {
                assert_eq!(a.you, Disc::Red);
                assert_eq!(b.you, Disc::Yellow);
                assert_eq!(a.status, GameStatus::Playing);
                assert_eq!(b.status, GameStatus::Playing);
                assert_eq!(a.round, 1);
            }
            other => panic!("expected States, got {other:?}"),
        }

        // Third player rejected with RoomFull + 4009
        let (mut ws3, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t3&name=Eve"))
            .await
            .unwrap();
        match recv_server_msg(&mut ws3).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::RoomFull),
            other => panic!("expected RoomFull, got {other:?}"),
        }
        match ws3.next().await.unwrap().unwrap() {
            TsMessage::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4009),
            other => panic!("expected close 4009, got {other:?}"),
        }

        // Yellow moves out of turn -> NotYourTurn + fresh State
        ws2.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::Drop {
                col: 0,
                expected_move_count: Some(0),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
        match recv_server_msg(&mut ws2).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::NotYourTurn),
            other => panic!("expected NotYourTurn, got {other:?}"),
        }
        match recv_server_msg(&mut ws2).await {
            ServerMsg::State { snapshot } => assert_eq!(snapshot.turn, Disc::Red),
            other => panic!("expected fresh State, got {other:?}"),
        }

        // Red sends stale expected_move_count -> StaleMove + fresh State
        ws1.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::Drop {
                col: 0,
                expected_move_count: Some(9),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
        match recv_server_msg(&mut ws1).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::StaleMove),
            other => panic!("expected StaleMove, got {other:?}"),
        }
        match recv_server_msg(&mut ws1).await {
            ServerMsg::State { snapshot } => assert_eq!(snapshot.move_count, 0),
            other => panic!("expected fresh State, got {other:?}"),
        }

        // Replace Red's socket with a second tab using same token t1
        let (mut ws1_new, _) =
            connect_async(format!("ws://{addr}/ws/{code}?token=t1&name=Alice"))
                .await
                .unwrap();
        match recv_server_msg(&mut ws1_new).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.you, Disc::Red);
                assert!(snapshot.red.as_ref().unwrap().connected);
            }
            other => panic!("expected State on ws1_new, got {other:?}"),
        }
        let _ = recv_server_msg(&mut ws2).await;
        match ws1.next().await.unwrap().unwrap() {
            TsMessage::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4000),
            other => panic!("expected close 4000 on replaced socket, got {other:?}"),
        }
        drop(ws1);

        // Sync request returns fresh State
        ws1_new
            .send(TsMessage::Text(
                serde_json::to_string(&ClientMsg::Sync).unwrap().into(),
            ))
            .await
            .unwrap();
        match recv_server_msg(&mut ws1_new).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.move_count, 0);
                assert!(snapshot.red.as_ref().unwrap().connected);
            }
            other => panic!("expected Sync State, got {other:?}"),
        }

        // Play a fast win for Red in col 0 (Yellow plays col 1)
        for step in 0..3u8 {
            ws1_new
                .send(TsMessage::Text(
                    serde_json::to_string(&ClientMsg::Drop {
                        col: 0,
                        expected_move_count: Some(step * 2),
                    })
                    .unwrap()
                    .into(),
                ))
                .await
                .unwrap();
            let _ = recv_server_msg(&mut ws1_new).await;
            let _ = recv_server_msg(&mut ws2).await;

            ws2.send(TsMessage::Text(
                serde_json::to_string(&ClientMsg::Drop {
                    col: 1,
                    expected_move_count: Some(step * 2 + 1),
                })
                .unwrap()
                .into(),
            ))
            .await
            .unwrap();
            let _ = recv_server_msg(&mut ws1_new).await;
            let _ = recv_server_msg(&mut ws2).await;
        }
        ws1_new
            .send(TsMessage::Text(
                serde_json::to_string(&ClientMsg::Drop {
                    col: 0,
                    expected_move_count: Some(6),
                })
                .unwrap()
                .into(),
            ))
            .await
            .unwrap();
        match recv_server_msg(&mut ws1_new).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.status, GameStatus::Won { winner: Disc::Red });
                assert_eq!(snapshot.scores.red, 1);
            }
            other => panic!("expected Won state, got {other:?}"),
        }
        let _ = recv_server_msg(&mut ws2).await;

        // Both request PlayAgain -> round 2 starts with Yellow
        ws1_new
            .send(TsMessage::Text(
                serde_json::to_string(&ClientMsg::PlayAgain).unwrap().into(),
            ))
            .await
            .unwrap();
        let _ = recv_server_msg(&mut ws1_new).await;
        let _ = recv_server_msg(&mut ws2).await;

        ws2.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::PlayAgain).unwrap().into(),
        ))
        .await
        .unwrap();
        match recv_server_msg(&mut ws2).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.status, GameStatus::Playing);
                assert_eq!(snapshot.round, 2);
                assert_eq!(snapshot.turn, Disc::Yellow);
                assert_eq!(snapshot.scores.red, 1);
            }
            other => panic!("expected round 2 Playing state, got {other:?}"),
        }
        let _ = recv_server_msg(&mut ws1_new).await;

        // Red exits session -> Yellow gets Closed state, new join gets SessionClosed + 4010
        ws1_new
            .send(TsMessage::Text(
                serde_json::to_string(&ClientMsg::Exit).unwrap().into(),
            ))
            .await
            .unwrap();

        match recv_server_msg(&mut ws2).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.status, GameStatus::Closed);
                assert_eq!(snapshot.closed_by.as_deref(), Some("Alice"));
            }
            other => panic!("expected Closed state on ws2, got {other:?}"),
        }

        let (mut ws4, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t1&name=Alice"))
            .await
            .unwrap();
        match recv_server_msg(&mut ws4).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::SessionClosed),
            other => panic!("expected SessionClosed, got {other:?}"),
        }
        match ws4.next().await.unwrap().unwrap() {
            TsMessage::Close(Some(frame)) => assert_eq!(u16::from(frame.code), 4010),
            other => panic!("expected close 4010, got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(web_dir);
    }

    #[tokio::test]
    async fn ws_disconnect_updates_opponent_and_invalid_json_returns_error() {
        let web_dir = temp_web_dir("ws_disc");
        let state = AppState::default();
        let app = build_router(state.clone(), &web_dir);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let created = build_router(state.clone(), &web_dir)
            .oneshot(Request::post("/api/rooms").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let code = json_body(created).await["code"]
            .as_str()
            .unwrap()
            .to_string();

        let (mut ws1, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t1&name=Alice"))
            .await
            .unwrap();
        let _ = recv_server_msg(&mut ws1).await;

        let (mut ws2, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t2&name=Bob"))
            .await
            .unwrap();
        let _ = recv_server_msg(&mut ws1).await;
        let _ = recv_server_msg(&mut ws2).await;

        // Invalid JSON -> InvalidMessage error
        ws1.send(TsMessage::Text("{not valid json".into()))
            .await
            .unwrap();
        match recv_server_msg(&mut ws1).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::InvalidMessage),
            other => panic!("expected InvalidMessage, got {other:?}"),
        }

        // Yellow closes connection -> Red receives State with yellow.connected == false
        ws2.close(None).await.unwrap();
        drop(ws2);
        match recv_server_msg(&mut ws1).await {
            ServerMsg::State { snapshot } => {
                assert!(!snapshot.yellow.as_ref().unwrap().connected);
                assert!(snapshot.red.as_ref().unwrap().connected);
            }
            other => panic!("expected State update on disconnect, got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(web_dir);
    }

    #[tokio::test]
    async fn ws_othello_create_place_autoflip_and_rematch() {
        use game_core::{CellPos, DiscCounts, LastMove, OthelloBoard};

        let pos = |row: u8, col: u8| CellPos { row, col };

        let web_dir = temp_web_dir("ws_othello");
        let state = AppState::default();
        let app = build_router(state.clone(), &web_dir);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let created_res = build_router(state.clone(), &web_dir)
            .oneshot(
                Request::post("/api/rooms")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"game":"othello"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(created_res.status(), StatusCode::CREATED);
        let created_json = json_body(created_res).await;
        assert_eq!(created_json["game"], "othello");
        let code = created_json["code"].as_str().unwrap().to_string();

        let status_res = build_router(state.clone(), &web_dir)
            .oneshot(
                Request::get(format!("/api/rooms/{code}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(status_res.status(), StatusCode::OK);
        assert_eq!(
            json_body(status_res).await,
            serde_json::json!({
                "exists": true,
                "joinable": true,
                "status": "waiting",
                "game": "othello"
            })
        );

        let (mut ws1, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t1&name=Alice"))
            .await
            .unwrap();
        match recv_server_msg(&mut ws1).await {
            ServerMsg::State { snapshot } => {
                assert_eq!(snapshot.game, GameKind::Othello);
                assert_eq!(snapshot.status, GameStatus::Waiting);
                assert_eq!(
                    snapshot.othello.as_ref().unwrap().counts,
                    DiscCounts { red: 2, yellow: 2 }
                );
            }
            other => panic!("expected Waiting state, got {other:?}"),
        }

        let (mut ws2, _) = connect_async(format!("ws://{addr}/ws/{code}?token=t2&name=Bob"))
            .await
            .unwrap();
        match (recv_server_msg(&mut ws1).await, recv_server_msg(&mut ws2).await) {
            (ServerMsg::State { snapshot: a }, ServerMsg::State { snapshot: b }) => {
                assert_eq!(a.status, GameStatus::Playing);
                assert_eq!(b.status, GameStatus::Playing);
                assert_eq!(a.turn, Disc::Red);
                let oth = a.othello.as_ref().unwrap();
                assert_eq!(oth.counts, DiscCounts { red: 2, yellow: 2 });
                assert_eq!(
                    oth.valid_moves,
                    vec![pos(2, 3), pos(3, 2), pos(4, 5), pos(5, 4)]
                );
            }
            other => panic!("expected initial Playing states, got {other:?}"),
        }

        // Drop in Othello room -> WrongGame + fresh State
        ws1.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::Drop {
                col: 3,
                expected_move_count: Some(0),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
        match recv_server_msg(&mut ws1).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::WrongGame),
            other => panic!("expected WrongGame error, got {other:?}"),
        }
        match recv_server_msg(&mut ws1).await {
            ServerMsg::State { snapshot } => assert_eq!(snapshot.move_count, 0),
            other => panic!("expected fresh State after WrongGame, got {other:?}"),
        }

        // Illegal Place -> InvalidMove + fresh State
        ws1.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::Place {
                row: 0,
                col: 0,
                expected_move_count: Some(0),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
        match recv_server_msg(&mut ws1).await {
            ServerMsg::Error { code, .. } => assert_eq!(code, ErrorCode::InvalidMove),
            other => panic!("expected InvalidMove error, got {other:?}"),
        }
        match recv_server_msg(&mut ws1).await {
            ServerMsg::State { snapshot } => assert_eq!(snapshot.move_count, 0),
            other => panic!("expected fresh State after InvalidMove, got {other:?}"),
        }

        // Move 1: Red places (2, 3) -> flips (3, 3)
        ws1.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::Place {
                row: 2,
                col: 3,
                expected_move_count: Some(0),
            })
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
        match (recv_server_msg(&mut ws1).await, recv_server_msg(&mut ws2).await) {
            (ServerMsg::State { snapshot: a }, ServerMsg::State { snapshot: b }) => {
                assert_eq!(a.move_count, 1);
                assert_eq!(a.turn, Disc::Yellow);
                assert_eq!(
                    a.last_move,
                    Some(LastMove {
                        row: 2,
                        col: 3,
                        disc: Disc::Red,
                    })
                );
                let oth = b.othello.as_ref().unwrap();
                assert_eq!(oth.board[2][3], Some(Disc::Red));
                assert_eq!(oth.board[3][3], Some(Disc::Red));
                assert_eq!(oth.last_flipped, vec![pos(3, 3)]);
                assert_eq!(oth.counts, DiscCounts { red: 4, yellow: 1 });
                assert_eq!(oth.valid_moves, vec![pos(2, 2), pos(2, 4), pos(4, 2)]);
            }
            other => panic!("expected States after move 1, got {other:?}"),
        }

        // Finish a 9-move Othello wipeout so Red wins cleanly
        let remaining_moves: [(Disc, u8, u8, u8); 8] = [
            (Disc::Yellow, 2, 2, 1),
            (Disc::Red, 2, 1, 2),
            (Disc::Yellow, 1, 3, 3),
            (Disc::Red, 0, 4, 4),
            (Disc::Yellow, 5, 3, 5),
            (Disc::Red, 6, 3, 6),
            (Disc::Yellow, 2, 4, 7),
            (Disc::Red, 3, 5, 8),
        ];

        for (seat, row, col, expected_move_count) in remaining_moves {
            let payload = serde_json::to_string(&ClientMsg::Place {
                row,
                col,
                expected_move_count: Some(expected_move_count),
            })
            .unwrap();
            match seat {
                Disc::Red => ws1.send(TsMessage::Text(payload.into())).await.unwrap(),
                Disc::Yellow => ws2.send(TsMessage::Text(payload.into())).await.unwrap(),
            }
            let s1 = recv_server_msg(&mut ws1).await;
            let s2 = recv_server_msg(&mut ws2).await;
            if expected_move_count == 8 {
                match (s1, s2) {
                    (ServerMsg::State { snapshot: a }, ServerMsg::State { snapshot: b }) => {
                        assert_eq!(a.status, GameStatus::Won { winner: Disc::Red });
                        assert_eq!(b.status, GameStatus::Won { winner: Disc::Red });
                        assert_eq!(a.scores.red, 1);
                        assert_eq!(a.othello.as_ref().unwrap().counts.yellow, 0);
                    }
                    other => panic!("expected Red Won states, got {other:?}"),
                }
            }
        }

        // Rematch: both request PlayAgain -> round 2 starts with Yellow (White)
        ws1.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::PlayAgain).unwrap().into(),
        ))
        .await
        .unwrap();
        let _ = recv_server_msg(&mut ws1).await;
        let _ = recv_server_msg(&mut ws2).await;

        ws2.send(TsMessage::Text(
            serde_json::to_string(&ClientMsg::PlayAgain).unwrap().into(),
        ))
        .await
        .unwrap();
        match (recv_server_msg(&mut ws1).await, recv_server_msg(&mut ws2).await) {
            (ServerMsg::State { snapshot: a }, ServerMsg::State { snapshot: b }) => {
                assert_eq!(a.status, GameStatus::Playing);
                assert_eq!(a.round, 2);
                assert_eq!(a.turn, Disc::Yellow);
                assert_eq!(a.move_count, 0);
                assert_eq!(a.scores.red, 1);
                let oth = b.othello.as_ref().unwrap();
                assert_eq!(oth.board, OthelloBoard::initial().0);
                assert_eq!(oth.counts, DiscCounts { red: 2, yellow: 2 });
                assert!(oth.last_flipped.is_empty());
                assert_eq!(oth.passed_by, None);
                assert_eq!(
                    oth.valid_moves,
                    vec![pos(2, 4), pos(3, 5), pos(4, 2), pos(5, 3)]
                );
            }
            other => panic!("expected round 2 Othello states, got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(web_dir);
    }
}
