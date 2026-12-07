use std::fmt::Write as _;
use std::time::Duration;

use game_core::{
    generate_code_from_bytes, normalize_code, ClientMsg, Disc, ErrorCode, GameError, GameKind,
    GameStatus, RoomState, ServerMsg, CODE_LEN,
};
use serde::{Deserialize, Serialize};
use worker::wasm_bindgen::{JsCast, JsValue};
use worker::*;

const ROOM_KEY: &str = "room";
const ROOM_TTL_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_ROOM_ALLOC_ATTEMPTS: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WsAttachment {
    seat: Disc,
    token: String,
    conn_id: u64,
}

#[derive(Deserialize, Default)]
struct CreateRoomReq {
    #[serde(default)]
    game: GameKind,
}

#[derive(Serialize)]
struct RoomStatusResp {
    exists: bool,
    joinable: bool,
    status: GameStatus,
    game: GameKind,
}

fn parse_create_room_game(body: &[u8]) -> std::result::Result<GameKind, ()> {
    if body.iter().all(|b| b.is_ascii_whitespace()) {
        Ok(GameKind::Connect4)
    } else {
        serde_json::from_slice::<CreateRoomReq>(body)
            .map(|req| req.game)
            .map_err(|_| ())
    }
}

fn game_query_param(game: GameKind) -> &'static str {
    match game {
        GameKind::Connect4 => "connect4",
        GameKind::Othello => "othello",
    }
}

fn parse_game_param(raw: Option<&str>) -> std::result::Result<GameKind, ()> {
    match raw {
        None | Some("") | Some("connect4") => Ok(GameKind::Connect4),
        Some("othello") => Ok(GameKind::Othello),
        Some(_) => Err(()),
    }
}

fn now_ms() -> u64 {
    Date::now().as_millis()
}

fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let global = js_sys::global();
    let crypto_val = js_sys::Reflect::get(&global, &JsValue::from_str("crypto"))?;
    if crypto_val.is_undefined() || crypto_val.is_null() {
        return Err(Error::RustError(
            "global crypto object is unavailable".into(),
        ));
    }
    let crypto: web_sys::Crypto = crypto_val.unchecked_into();
    let mut buf = [0u8; N];
    crypto.get_random_values_with_u8_array(&mut buf)?;
    Ok(buf)
}

fn random_hex_token() -> Result<String> {
    let bytes: [u8; 16] = random_bytes()?;
    let mut hex = String::with_capacity(32);
    for b in bytes {
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn seat_tag(seat: Disc) -> &'static str {
    match seat {
        Disc::Red => "red",
        Disc::Yellow => "yellow",
    }
}

fn map_close_code(code: ErrorCode) -> u16 {
    match code {
        ErrorCode::RoomNotFound => 4004,
        ErrorCode::RoomFull => 4009,
        ErrorCode::SessionClosed => 4010,
        _ => 4000,
    }
}

fn safe_close_code(code: usize) -> u16 {
    if code == 1000 || (3000..=4999).contains(&code) {
        code as u16
    } else {
        1000
    }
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

fn send_msg(ws: &WebSocket, msg: &ServerMsg) {
    if let Ok(json) = msg.to_json() {
        let _ = ws.send_with_str(&json);
    }
}

fn json_error(error: &str, status: u16) -> Result<Response> {
    Ok(Response::from_json(&serde_json::json!({ "error": error }))?.with_status(status))
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    Router::new()
        .get("/api/health", |_, _| {
            Response::from_json(&serde_json::json!({ "ok": true }))
        })
        .post_async("/api/rooms", |mut req, ctx| async move {
            let body = req.bytes().await?;
            let Ok(game) = parse_create_room_game(&body) else {
                return json_error("invalid_request", 400);
            };
            let game_param = game_query_param(game);

            let ns = ctx.durable_object("GAME_ROOMS")?;
            for _ in 0..MAX_ROOM_ALLOC_ATTEMPTS {
                let bytes = random_bytes::<CODE_LEN>()?;
                let code = generate_code_from_bytes(bytes);
                let stub = ns.get_by_name(&code)?;

                let mut init = RequestInit::new();
                init.with_method(Method::Post);
                let do_req = Request::new_with_init(
                    &format!("https://do/internal/init?code={code}&game={game_param}"),
                    &init,
                )?;
                let resp = stub.fetch_with_request(do_req).await?;

                match resp.status_code() {
                    201 => {
                        return Ok(Response::from_json(&serde_json::json!({
                            "code": code,
                            "game": game,
                        }))?
                        .with_status(201));
                    }
                    409 => continue,
                    status => {
                        return Ok(Response::from_json(&serde_json::json!({
                            "error": "room_init_failed",
                            "status": status,
                        }))?
                        .with_status(502));
                    }
                }
            }

            json_error("room_allocation_failed", 503)
        })
        .get_async("/api/rooms/:code", |req, ctx| async move {
            let raw_code = ctx.param("code").map(String::as_str).unwrap_or("");
            let Some(code) = normalize_code(raw_code) else {
                return json_error("invalid_code", 400);
            };

            let mut do_url = Url::parse("https://do/internal/status")?;
            if let Some((_, token)) = req.url()?.query_pairs().find(|(k, _)| k == "token") {
                do_url.query_pairs_mut().append_pair("token", &token);
            }

            let stub = ctx.durable_object("GAME_ROOMS")?.get_by_name(&code)?;
            stub.fetch_with_str(do_url.as_str()).await
        })
        .get_async("/ws/:code", |req, ctx| async move {
            let raw_code = ctx.param("code").map(String::as_str).unwrap_or("");
            let Some(code) = normalize_code(raw_code) else {
                return json_error("invalid_code", 400);
            };

            let stub = ctx.durable_object("GAME_ROOMS")?.get_by_name(&code)?;
            stub.fetch_with_request(req).await
        })
        .or_else_any_method("/", |_, _| json_error("not_found", 404))
        .or_else_any_method("/*rest", |_, _| json_error("not_found", 404))
        .run(req, env)
        .await
}

#[durable_object]
pub struct GameRoom {
    state: State,
    #[allow(dead_code)]
    env: Env,
}

impl GameRoom {
    async fn load_room(&self) -> Result<Option<RoomState>> {
        let Some(raw) = self.state.storage().get::<String>(ROOM_KEY).await? else {
            return Ok(None);
        };
        let room = serde_json::from_str(&raw)?;
        Ok(Some(room))
    }

    async fn save_room(&self, room: &RoomState) -> Result<()> {
        let raw = serde_json::to_string(room)?;
        self.state.storage().put(ROOM_KEY, raw).await?;
        self.state
            .storage()
            .set_alarm(Duration::from_millis(ROOM_TTL_MS))
            .await?;
        Ok(())
    }

    fn broadcast_state(&self, room: &RoomState) {
        self.broadcast_state_excluding(room, None);
    }

    fn broadcast_state_excluding(&self, room: &RoomState, exclude_conn_id: Option<u64>) {
        let sockets = self.state.get_websockets();
        let mut latest_red: Option<u64> = None;
        let mut latest_yellow: Option<u64> = None;
        let mut attached: Vec<(WebSocket, WsAttachment)> = Vec::with_capacity(sockets.len());

        for ws in sockets {
            if let Ok(Some(att)) = ws.deserialize_attachment::<WsAttachment>() {
                if exclude_conn_id == Some(att.conn_id) {
                    continue;
                }
                match att.seat {
                    Disc::Red => {
                        if latest_red.is_none_or(|cur| att.conn_id > cur) {
                            latest_red = Some(att.conn_id);
                        }
                    }
                    Disc::Yellow => {
                        if latest_yellow.is_none_or(|cur| att.conn_id > cur) {
                            latest_yellow = Some(att.conn_id);
                        }
                    }
                }
                attached.push((ws, att));
            }
        }

        for (ws, att) in attached {
            let is_latest = match att.seat {
                Disc::Red => latest_red == Some(att.conn_id),
                Disc::Yellow => latest_yellow == Some(att.conn_id),
            };
            if !is_latest {
                continue;
            }
            let msg = ServerMsg::State {
                snapshot: room.snapshot(att.seat),
            };
            send_msg(&ws, &msg);
        }
    }

    fn reject_ws(
        &self,
        pair: WebSocketPair,
        err: GameError,
        reason_override: Option<&str>,
    ) -> Result<Response> {
        let close_code = map_close_code(err.code);
        let reason = reason_override
            .unwrap_or_else(|| truncate_close_reason(&err.message))
            .to_owned();
        pair.server.accept()?;
        send_msg(&pair.server, &err.into_server_msg());
        let _ = pair.server.close(Some(close_code), Some(reason.as_str()));
        Response::from_websocket(pair.client)
    }

    async fn handle_init(&self, req: &Request) -> Result<Response> {
        let url = req.url()?;
        let mut raw_code = String::new();
        let mut raw_game: Option<String> = None;
        for (k, v) in url.query_pairs() {
            match k.as_ref() {
                "code" => raw_code = v.into_owned(),
                "game" => raw_game = Some(v.into_owned()),
                _ => {}
            }
        }
        let Some(code) = normalize_code(&raw_code) else {
            return json_error("invalid_code", 400);
        };
        let Ok(game) = parse_game_param(raw_game.as_deref()) else {
            return json_error("invalid_request", 400);
        };

        let now = now_ms();
        if let Some(existing) = self.load_room().await? {
            if existing.created
                && existing.status != GameStatus::Closed
                && now.saturating_sub(existing.last_activity_ms) < ROOM_TTL_MS
            {
                return json_error("room_exists", 409);
            }
            for old_ws in self.state.get_websockets() {
                let _ = old_ws.close(Some(4010), Some("session_closed"));
            }
        }

        let room = RoomState::create_with_game(code, game, now);
        self.save_room(&room).await?;
        Ok(Response::from_json(&serde_json::json!({ "ok": true }))?.with_status(201))
    }

    async fn handle_status(&self, req: &Request) -> Result<Response> {
        let token = req
            .url()?
            .query_pairs()
            .find(|(k, _)| k == "token")
            .map(|(_, v)| v.into_owned())
            .filter(|t| !t.is_empty());

        let Some(room) = self.load_room().await? else {
            return json_error("room_not_found", 404);
        };
        if !room.created {
            return json_error("room_not_found", 404);
        }

        Response::from_json(&RoomStatusResp {
            exists: true,
            joinable: room.is_joinable(token.as_deref()),
            status: room.status,
            game: room.game,
        })
    }

    async fn handle_ws_upgrade(&self, req: &Request) -> Result<Response> {
        let url = req.url()?;
        let mut token = String::new();
        let mut name = String::new();
        for (k, v) in url.query_pairs() {
            match k.as_ref() {
                "token" => token = v.into_owned(),
                "name" => name = v.into_owned(),
                _ => {}
            }
        }
        if token.trim().is_empty() {
            token = random_hex_token()?;
        }

        let pair = WebSocketPair::new()?;
        let Some(mut room) = self.load_room().await? else {
            return self.reject_ws(
                pair,
                GameError::new(ErrorCode::RoomNotFound, "Room does not exist"),
                Some("room_not_found"),
            );
        };
        if !room.created {
            return self.reject_ws(
                pair,
                GameError::new(ErrorCode::RoomNotFound, "Room does not exist"),
                Some("room_not_found"),
            );
        }

        let now = now_ms();
        let seat = match room.join_or_reconnect(&token, &name, now) {
            Ok(seat) => seat,
            Err(err) => return self.reject_ws(pair, err, None),
        };

        let conn_id = room.allocate_conn_id();
        let tag = seat_tag(seat);
        for old_ws in self.state.get_websockets_with_tag(tag) {
            let _ = old_ws.close(Some(4000), Some("replaced"));
        }

        self.state.accept_websocket_with_tags(&pair.server, &[tag]);
        pair.server.serialize_attachment(&WsAttachment {
            seat,
            token,
            conn_id,
        })?;

        self.save_room(&room).await?;
        self.broadcast_state(&room);
        Response::from_websocket(pair.client)
    }

    async fn handle_ws_disconnect(&self, ws: WebSocket) -> Result<()> {
        let Ok(Some(att)) = ws.deserialize_attachment::<WsAttachment>() else {
            return Ok(());
        };
        let tag = seat_tag(att.seat);
        let has_newer_socket = self
            .state
            .get_websockets_with_tag(tag)
            .into_iter()
            .any(|other| {
                other
                    .deserialize_attachment::<WsAttachment>()
                    .ok()
                    .flatten()
                    .is_some_and(|other_att| other_att.conn_id > att.conn_id)
            });
        if has_newer_socket {
            return Ok(());
        }

        let Some(mut room) = self.load_room().await? else {
            return Ok(());
        };
        let currently_connected = match att.seat {
            Disc::Red => room.red.as_ref().is_some_and(|p| p.connected),
            Disc::Yellow => room.yellow.as_ref().is_some_and(|p| p.connected),
        };
        if currently_connected {
            room.set_connected(att.seat, false, now_ms());
            self.save_room(&room).await?;
            self.broadcast_state_excluding(&room, Some(att.conn_id));
        }
        Ok(())
    }
}

impl DurableObject for GameRoom {
    fn new(state: State, env: Env) -> Self {
        if let Ok(pair) = WebSocketRequestResponsePair::new("ping", "pong") {
            state.set_websocket_auto_response(&pair);
        }
        Self { state, env }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let path = req.path();
        if path == "/internal/init" {
            if req.method() != Method::Post {
                return json_error("method_not_allowed", 405);
            }
            return self.handle_init(&req).await;
        }
        if path == "/internal/status" {
            return self.handle_status(&req).await;
        }

        let is_ws_upgrade = req
            .headers()
            .get("upgrade")?
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
        if is_ws_upgrade || path.starts_with("/ws/") {
            if !is_ws_upgrade {
                return json_error("upgrade_required", 426);
            }
            return self.handle_ws_upgrade(&req).await;
        }

        json_error("not_found", 404)
    }

    async fn websocket_message(
        &self,
        ws: WebSocket,
        message: WebSocketIncomingMessage,
    ) -> Result<()> {
        let text = match message {
            WebSocketIncomingMessage::String(s) => s,
            WebSocketIncomingMessage::Binary(_) => {
                let err = GameError::new(
                    ErrorCode::InvalidMessage,
                    "Binary messages are not supported",
                );
                send_msg(&ws, &err.into_server_msg());
                return Ok(());
            }
        };

        if text == "ping" {
            let _ = ws.send_with_str("pong");
            return Ok(());
        }

        let Ok(Some(att)) = ws.deserialize_attachment::<WsAttachment>() else {
            return Ok(());
        };
        let Some(mut room) = self.load_room().await? else {
            return Ok(());
        };

        let client_msg = match ClientMsg::from_json(&text) {
            Ok(msg) => msg,
            Err(err) => {
                send_msg(&ws, &err.into_server_msg());
                return Ok(());
            }
        };

        match client_msg {
            ClientMsg::Sync => {
                send_msg(
                    &ws,
                    &ServerMsg::State {
                        snapshot: room.snapshot(att.seat),
                    },
                );
            }
            ClientMsg::Drop {
                col,
                expected_move_count,
            } => match room.apply_drop(att.seat, col, expected_move_count, now_ms()) {
                Ok(()) => {
                    self.save_room(&room).await?;
                    self.broadcast_state(&room);
                }
                Err(err) => {
                    let code_kind = err.code;
                    send_msg(&ws, &err.into_server_msg());
                    if matches!(
                        code_kind,
                        ErrorCode::StaleMove
                            | ErrorCode::NotYourTurn
                            | ErrorCode::WrongGame
                            | ErrorCode::InvalidMove
                    ) {
                        send_msg(
                            &ws,
                            &ServerMsg::State {
                                snapshot: room.snapshot(att.seat),
                            },
                        );
                    }
                }
            },
            ClientMsg::Place {
                row,
                col,
                expected_move_count,
            } => match room.apply_place(att.seat, row, col, expected_move_count, now_ms()) {
                Ok(()) => {
                    self.save_room(&room).await?;
                    self.broadcast_state(&room);
                }
                Err(err) => {
                    let code_kind = err.code;
                    send_msg(&ws, &err.into_server_msg());
                    if matches!(
                        code_kind,
                        ErrorCode::StaleMove
                            | ErrorCode::NotYourTurn
                            | ErrorCode::WrongGame
                            | ErrorCode::InvalidMove
                    ) {
                        send_msg(
                            &ws,
                            &ServerMsg::State {
                                snapshot: room.snapshot(att.seat),
                            },
                        );
                    }
                }
            },
            ClientMsg::PlayAgain => match room.request_rematch(att.seat, now_ms()) {
                Ok(()) => {
                    self.save_room(&room).await?;
                    self.broadcast_state(&room);
                }
                Err(err) => {
                    send_msg(&ws, &err.into_server_msg());
                }
            },
            ClientMsg::Exit => {
                room.leave_session(att.seat, now_ms());
                self.save_room(&room).await?;
                self.broadcast_state(&room);
                let _ = ws.close(Some(1000), Some("Session closed"));
            }
        }

        Ok(())
    }

    async fn websocket_close(
        &self,
        ws: WebSocket,
        code: usize,
        reason: String,
        _was_clean: bool,
    ) -> Result<()> {
        let _ = ws.close(
            Some(safe_close_code(code)),
            Some(truncate_close_reason(&reason)),
        );
        self.handle_ws_disconnect(ws).await
    }

    async fn websocket_error(&self, ws: WebSocket, _error: Error) -> Result<()> {
        self.handle_ws_disconnect(ws).await
    }

    async fn alarm(&self) -> Result<Response> {
        if let Some(room) = self.load_room().await? {
            if self.state.get_websockets().is_empty() {
                let expired = now_ms().saturating_sub(room.last_activity_ms) >= ROOM_TTL_MS;
                if expired || room.status == GameStatus::Closed {
                    self.state.storage().delete_all().await?;
                } else {
                    let remaining = ROOM_TTL_MS
                        .saturating_sub(now_ms().saturating_sub(room.last_activity_ms))
                        .max(1_000);
                    self.state
                        .storage()
                        .set_alarm(Duration::from_millis(remaining))
                        .await?;
                }
            } else {
                self.state
                    .storage()
                    .set_alarm(Duration::from_millis(ROOM_TTL_MS))
                    .await?;
            }
        }
        Response::ok("ok")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_code_and_reason_helpers() {
        assert_eq!(map_close_code(ErrorCode::RoomNotFound), 4004);
        assert_eq!(map_close_code(ErrorCode::RoomFull), 4009);
        assert_eq!(map_close_code(ErrorCode::SessionClosed), 4010);
        assert_eq!(map_close_code(ErrorCode::InvalidMessage), 4000);

        assert_eq!(safe_close_code(1000), 1000);
        assert_eq!(safe_close_code(4004), 4004);
        assert_eq!(safe_close_code(1005), 1000);
        assert_eq!(safe_close_code(1006), 1000);
        assert_eq!(safe_close_code(1015), 1000);

        assert_eq!(seat_tag(Disc::Red), "red");
        assert_eq!(seat_tag(Disc::Yellow), "yellow");

        let long_ascii = "a".repeat(200);
        assert_eq!(truncate_close_reason(&long_ascii).len(), 123);

        let emojis = "😀".repeat(40); // 160 bytes -> max 30 emojis (120 bytes <= 123)
        let truncated = truncate_close_reason(&emojis);
        assert_eq!(truncated.len(), 120);
        assert!(truncated.is_char_boundary(truncated.len()));
    }

    #[test]
    fn attachment_and_status_serialization_contract() {
        let att = WsAttachment {
            seat: Disc::Yellow,
            token: "tok_123".to_string(),
            conn_id: 42,
        };
        let raw = serde_json::to_string(&att).unwrap();
        let back: WsAttachment = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.seat, Disc::Yellow);
        assert_eq!(back.token, "tok_123");
        assert_eq!(back.conn_id, 42);

        let status = RoomStatusResp {
            exists: true,
            joinable: false,
            status: GameStatus::Won { winner: Disc::Red },
            game: GameKind::Connect4,
        };
        let val = serde_json::to_value(&status).unwrap();
        assert_eq!(
            val,
            serde_json::json!({
                "exists": true,
                "joinable": false,
                "status": { "won": { "winner": "red" } },
                "game": "connect4"
            })
        );

        let othello_status = RoomStatusResp {
            exists: true,
            joinable: true,
            status: GameStatus::Waiting,
            game: GameKind::Othello,
        };
        assert_eq!(
            serde_json::to_value(&othello_status).unwrap(),
            serde_json::json!({
                "exists": true,
                "joinable": true,
                "status": "waiting",
                "game": "othello"
            })
        );
    }

    #[test]
    fn parse_create_room_game_and_query_param() {
        assert_eq!(parse_create_room_game(b""), Ok(GameKind::Connect4));
        assert_eq!(parse_create_room_game(b"  \n\t "), Ok(GameKind::Connect4));
        assert_eq!(parse_create_room_game(b"{}"), Ok(GameKind::Connect4));
        assert_eq!(
            parse_create_room_game(br#"{"game":"connect4"}"#),
            Ok(GameKind::Connect4)
        );
        assert_eq!(
            parse_create_room_game(br#"{"game":"othello"}"#),
            Ok(GameKind::Othello)
        );
        assert!(parse_create_room_game(br#"{"game":"chess"}"#).is_err());
        assert!(parse_create_room_game(b"{invalid").is_err());

        assert_eq!(parse_game_param(None), Ok(GameKind::Connect4));
        assert_eq!(parse_game_param(Some("")), Ok(GameKind::Connect4));
        assert_eq!(parse_game_param(Some("connect4")), Ok(GameKind::Connect4));
        assert_eq!(parse_game_param(Some("othello")), Ok(GameKind::Othello));
        assert!(parse_game_param(Some("chess")).is_err());

        assert_eq!(game_query_param(GameKind::Connect4), "connect4");
        assert_eq!(game_query_param(GameKind::Othello), "othello");
    }
}
