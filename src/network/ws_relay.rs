use glam::IVec3;
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{BinaryType, CloseEvent, ErrorEvent, MessageEvent, WebSocket};
use web_time::Instant;

use crate::network::protocol::{NetPacket, RemotePlayerState, SyncedMobState};
use crate::world::dimension::DimensionId;
use crate::network::auth_client::CubexToken;
use crate::network::relay::{
    decode_hmac_relay_frame, decode_relay_frame, derive_hmac_session_key, encode_hmac_relay_frame,
    encode_relay_frame, format_relay_invite, generate_client_nonce, normalize_room_code,
    PrivateServerSessionInfo, RelayEvent, RelayPayload, RelayRole, RelayRoomMeta, ReplayWindow,
    RELAY_KEEPALIVE_INTERVAL,
};

#[derive(Deserialize)]
struct WsControlReply {
    ok: Option<bool>,
    error: Option<String>,
    code: Option<String>,
    server_nonce: Option<String>,
    seed: Option<u64>,
    world_type: Option<String>,
    spawn_pos: Option<[f32; 3]>,
    host_name: Option<String>,
    event: Option<String>,
    peer: Option<String>,
    player_name: Option<String>,
    peers: Option<usize>,
}

struct WsSharedState {
    inbox: VecDeque<Vec<u8>>,
    opened: bool,
    closed: bool,
    error: Option<String>,
}

pub fn normalize_ws_relay_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        return trimmed.to_string();
    }
    let page_https = web_sys::window()
        .and_then(|w| w.location().protocol().ok())
        .map(|p| p == "https:")
        .unwrap_or(false);
    let scheme = if page_https { "wss://" } else { "ws://" };

    let host_port = trimmed.trim_end_matches('/');
    let normalized = if host_port.is_empty() {
        format!("{scheme}192.168.0.146:8080")
    } else if let Some((h, p)) = host_port.rsplit_once(':') {
        if p == "30000" {
            format!("{scheme}{h}:8080")
        } else {
            format!("{scheme}{h}:{p}")
        }
    } else if scheme == "ws://" {
        format!("{scheme}{host_port}:8080")
    } else {
        format!("{scheme}{host_port}")
    };
    normalized
}

pub struct WsRelayClient {
    pub role: RelayRole,
    pub code: String,
    pub ws_url: String,
    pub meta: RelayRoomMeta,
    pub peer_count: usize,
    pub connected: bool,
    pub ready: bool,
    pub error_msg: Option<String>,
    ws: WebSocket,
    shared: Rc<RefCell<WsSharedState>>,
    handshake_json: String,
    handshake_sent: bool,
    last_ping: Instant,
    player_name: String,
    left_sent: bool,
    client_nonce: String,
    auth_pubkey: String,
    hmac_key: Option<[u8; 32]>,
    tx_seq: std::cell::Cell<u64>,
    rx_replay: ReplayWindow,
    _onopen: Closure<dyn FnMut()>,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(ErrorEvent)>,
    _onclose: Closure<dyn FnMut(CloseEvent)>,
}

impl WsRelayClient {
    fn open_socket(
        role: RelayRole,
        relay_addr: &str,
        initial_code: String,
        player_name: String,
        meta: RelayRoomMeta,
        handshake_json: String,
        client_nonce: String,
        auth_pubkey: String,
    ) -> anyhow::Result<Self> {
        let ws_url = normalize_ws_relay_url(relay_addr);
        let ws = WebSocket::new(&ws_url)
            .map_err(|e| anyhow::anyhow!("WebSocket connect to {ws_url} failed: {e:?}"))?;
        ws.set_binary_type(BinaryType::Arraybuffer);

        let shared = Rc::new(RefCell::new(WsSharedState {
            inbox: VecDeque::new(),
            opened: false,
            closed: false,
            error: None,
        }));

        let st_open = shared.clone();
        let onopen = Closure::<dyn FnMut()>::new(move || {
            st_open.borrow_mut().opened = true;
        });
        ws.set_onopen(Some(onopen.as_ref().unchecked_ref()));

        let st_msg = shared.clone();
        let onmessage = Closure::<dyn FnMut(MessageEvent)>::new(move |ev: MessageEvent| {
            let data = ev.data();
            if let Some(txt) = data.as_string() {
                st_msg.borrow_mut().inbox.push_back(txt.into_bytes());
            } else if let Ok(buf) = data.dyn_into::<js_sys::ArrayBuffer>() {
                let bytes = js_sys::Uint8Array::new(&buf).to_vec();
                st_msg.borrow_mut().inbox.push_back(bytes);
            }
        });
        ws.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

        let st_err = shared.clone();
        let onerror = Closure::<dyn FnMut(ErrorEvent)>::new(move |ev: ErrorEvent| {
            let msg = ev.message();
            let reason = if msg.is_empty() {
                "WebSocket relay connection error (check LAN HTTP vs HTTPS/WSS or server port 8080)"
                    .into()
            } else {
                msg
            };
            st_err.borrow_mut().error = Some(reason);
        });
        ws.set_onerror(Some(onerror.as_ref().unchecked_ref()));

        let st_close = shared.clone();
        let onclose = Closure::<dyn FnMut(CloseEvent)>::new(move |_ev: CloseEvent| {
            st_close.borrow_mut().closed = true;
        });
        ws.set_onclose(Some(onclose.as_ref().unchecked_ref()));

        Ok(Self {
            role,
            code: initial_code,
            ws_url,
            meta,
            peer_count: 0,
            connected: false,
            ready: false,
            error_msg: None,
            ws,
            shared,
            handshake_json,
            handshake_sent: false,
            last_ping: Instant::now(),
            player_name,
            left_sent: false,
            client_nonce,
            auth_pubkey,
            hmac_key: None,
            tx_seq: std::cell::Cell::new(1),
            rx_replay: ReplayWindow::default(),
            _onopen: onopen,
            _onmessage: onmessage,
            _onerror: onerror,
            _onclose: onclose,
        })
    }

    pub fn connect_host(
        relay_addr: &str,
        secret: &str,
        room_password: &str,
        player_name: &str,
        meta: RelayRoomMeta,
    ) -> anyhow::Result<Self> {
        Self::connect_host_with_auth(relay_addr, secret, room_password, player_name, meta, None)
    }

    pub fn connect_host_with_auth(
        relay_addr: &str,
        secret: &str,
        room_password: &str,
        player_name: &str,
        meta: RelayRoomMeta,
        cubex_token: Option<&CubexToken>,
    ) -> anyhow::Result<Self> {
        let client_nonce = generate_client_nonce();
        let auth_pubkey = cubex_token
            .map(|t| t.pubkey.clone())
            .unwrap_or_else(|| "anon".into());
        let mut req = serde_json::json!({
            "action": "create_room",
            "secret": secret,
            "room_password": room_password,
            "seed": meta.seed,
            "world_type": meta.world_type,
            "spawn_pos": meta.spawn_pos,
            "player_name": player_name,
            "client_nonce": client_nonce,
        });
        if let Some(tok) = cubex_token {
            req["cubex_token"] = serde_json::to_value(tok)?;
        }
        Self::open_socket(
            RelayRole::Host,
            relay_addr,
            String::new(),
            player_name.to_string(),
            meta,
            req.to_string(),
            client_nonce,
            auth_pubkey,
        )
    }

    pub fn connect_join(
        relay_addr: &str,
        room_code: &str,
        room_password: &str,
        player_name: &str,
    ) -> anyhow::Result<Self> {
        Self::connect_join_with_auth(relay_addr, room_code, room_password, player_name, None)
    }

    pub fn connect_join_with_auth(
        relay_addr: &str,
        room_code: &str,
        room_password: &str,
        player_name: &str,
        cubex_token: Option<&CubexToken>,
    ) -> anyhow::Result<Self> {
        let code = normalize_room_code(room_code)?;
        let client_nonce = generate_client_nonce();
        let auth_pubkey = cubex_token
            .map(|t| t.pubkey.clone())
            .unwrap_or_else(|| "anon".into());
        let mut req = serde_json::json!({
            "action": "join_room",
            "code": code,
            "room_password": room_password,
            "player_name": player_name,
            "client_nonce": client_nonce,
        });
        if let Some(tok) = cubex_token {
            req["cubex_token"] = serde_json::to_value(tok)?;
        }
        Self::open_socket(
            RelayRole::Client,
            relay_addr,
            code,
            player_name.to_string(),
            RelayRoomMeta::default(),
            req.to_string(),
            client_nonce,
            auth_pubkey,
        )
    }

    pub fn invite_string(&self) -> String {
        if self.code.is_empty() {
            String::new()
        } else {
            format_relay_invite(&self.ws_url, &self.code)
        }
    }

    pub fn session_info(&self) -> PrivateServerSessionInfo {
        let status_msg = if let Some(ref e) = self.error_msg {
            e.clone()
        } else if !self.connected {
            format!("Connecting WebSocket {}...", self.ws_url)
        } else if !self.ready {
            "Authenticating Private Room...".into()
        } else {
            match self.role {
                RelayRole::Host => format!(
                    "Hosting room CBX-{} ({} peer{})",
                    self.code,
                    self.peer_count,
                    if self.peer_count == 1 { "" } else { "s" }
                ),
                RelayRole::Client => format!("Joined WebSocket room CBX-{}", self.code),
            }
        };
        PrivateServerSessionInfo {
            active: self.ready && self.error_msg.is_none(),
            role: Some(self.role),
            room_code: self.code.clone(),
            relay_addr: self.ws_url.clone(),
            peer_count: self.peer_count,
            connecting: !self.ready && self.error_msg.is_none(),
            status_msg,
            error_msg: self.error_msg.clone(),
        }
    }

    fn send_json_str(&self, json: &serde_json::Value) {
        if self.ws.ready_state() == WebSocket::OPEN {
            let _ = self.ws.send_with_str(&json.to_string());
        }
    }

    fn send_payload(&self, payload: &RelayPayload) {
        if !self.ready || self.code.is_empty() || self.ws.ready_state() != WebSocket::OPEN {
            return;
        }
        if let Ok(json_bytes) = serde_json::to_vec(payload) {
            let frame_res = if let Some(ref key) = self.hmac_key {
                let seq = self.tx_seq.get();
                self.tx_seq.set(seq.wrapping_add(1));
                encode_hmac_relay_frame(&self.code, key, seq, &json_bytes)
            } else {
                encode_relay_frame(&self.code, &json_bytes)
            };
            if let Ok(frame) = frame_res {
                let _ = self.ws.send_with_u8_array(&frame);
            }
        }
    }

    pub fn send_player_move(&self, state: &RemotePlayerState) {
        self.send_payload(&RelayPayload::Move {
            player_name: state.player_name.clone(),
            x: state.x,
            y: state.y,
            z: state.z,
            yaw: state.yaw,
            pitch: state.pitch,
            swinging: state.swinging,
            sneaking: state.sneaking,
            sprinting: state.sprinting,
            held_item: state.held_item.clone(),
            dimension: state.dimension,
        });
    }

    pub fn send_block_edit(
        &self,
        pos: IVec3,
        node_name: &str,
        param1: u8,
        param2: u8,
    ) {
        self.send_block_edit_in_dim(DimensionId::Overworld, pos, node_name, param1, param2);
    }

    pub fn send_block_edit_in_dim(
        &self,
        dimension: DimensionId,
        pos: IVec3,
        node_name: &str,
        param1: u8,
        param2: u8,
    ) {
        self.send_payload(&RelayPayload::Block {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            node_name: node_name.to_string(),
            param1,
            param2,
            dimension,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_boss_state(
        &self,
        dimension: DimensionId,
        boss_name: &str,
        hp: i32,
        max_hp: i32,
        pos: glam::Vec3,
        yaw: f32,
        phase: u8,
        defeated: bool,
    ) {
        self.send_payload(&RelayPayload::BossState {
            dimension,
            boss_name: boss_name.to_string(),
            hp,
            max_hp,
            x: pos.x,
            y: pos.y,
            z: pos.z,
            yaw,
            phase,
            defeated,
        });
    }

    pub fn send_crystal_destroyed(&self, pillar_idx: u8) {
        self.send_payload(&RelayPayload::CrystalDestroyed { pillar_idx });
    }

    pub fn send_mob_snapshot(&self, dimension: DimensionId, mobs: Vec<SyncedMobState>) {
        self.send_payload(&RelayPayload::MobSnapshot { dimension, mobs });
    }

    pub fn send_chat(&self, sender: &str, message: &str) {
        self.send_payload(&RelayPayload::Chat {
            sender: sender.to_string(),
            message: message.to_string(),
        });
    }

    pub fn send_leave(&mut self, player_name: &str) {
        if self.left_sent {
            return;
        }
        self.left_sent = true;
        self.send_payload(&RelayPayload::Leave {
            player_name: player_name.to_string(),
        });
        if !self.code.is_empty() {
            self.send_json_str(&serde_json::json!({
                "action": "leave_room",
                "code": self.code,
            }));
        }
        let _ = self.ws.close();
    }

    pub fn poll_events(&mut self) -> Vec<RelayEvent> {
        let (opened, closed, err_opt, drained) = {
            let mut st = self.shared.borrow_mut();
            let drained: Vec<Vec<u8>> = st.inbox.drain(..).collect();
            (st.opened, st.closed, st.error.take(), drained)
        };

        if let Some(e) = err_opt {
            self.error_msg = Some(e);
        }
        if closed && self.error_msg.is_none() && !self.left_sent {
            self.error_msg = Some("WebSocket relay connection closed".into());
        }
        if opened && !self.handshake_sent {
            self.connected = true;
            if self.ws.ready_state() == WebSocket::OPEN {
                let _ = self.ws.send_with_str(&self.handshake_json);
                self.handshake_sent = true;
                self.last_ping = Instant::now();
            }
        }
        if self.ready && self.last_ping.elapsed() >= RELAY_KEEPALIVE_INTERVAL {
            self.last_ping = Instant::now();
            self.send_json_str(&serde_json::json!({
                "action": "ping",
                "code": self.code,
            }));
        }

        let mut events = Vec::new();
        for pkt in drained {
            let decoded = if let Some(ref key) = self.hmac_key {
                decode_hmac_relay_frame(&pkt, key, &mut self.rx_replay)
            } else {
                decode_relay_frame(&pkt)
            };
            if let Some(payload_bytes) = decoded {
                if let Ok(rp) = serde_json::from_slice::<RelayPayload>(payload_bytes) {
                    events.push(RelayEvent::Packet(rp.into_net_packet()));
                }
            } else if pkt.starts_with(b"{") {
                if let Ok(ctrl) = serde_json::from_slice::<WsControlReply>(&pkt) {
                    if let Some(false) = ctrl.ok {
                        self.error_msg = Some(
                            ctrl.error
                                .unwrap_or_else(|| "Relay rejected request".into()),
                        );
                        continue;
                    }
                    if !self.ready && ctrl.ok == Some(true) {
                        if let Some(c) = ctrl.code {
                            if let Ok(norm) = normalize_room_code(&c) {
                                self.code = norm;
                            } else {
                                self.code = c;
                            }
                        }
                        if let Some(ref sn) = ctrl.server_nonce {
                            let sn_trim = sn.trim();
                            if !sn_trim.is_empty() && !self.code.is_empty() {
                                self.hmac_key = Some(derive_hmac_session_key(
                                    sn_trim,
                                    &self.client_nonce,
                                    &self.code,
                                    &self.auth_pubkey,
                                ));
                            }
                        }
                        if let Some(s) = ctrl.seed {
                            self.meta.seed = s;
                        }
                        if let Some(wt) = ctrl.world_type {
                            if !wt.trim().is_empty() {
                                self.meta.world_type = wt;
                            }
                        }
                        if let Some(sp) = ctrl.spawn_pos {
                            self.meta.spawn_pos = Some(sp);
                        }
                        if let Some(hn) = ctrl.host_name {
                            if !hn.trim().is_empty() {
                                self.meta.host_name = hn;
                            }
                        }
                        self.ready = true;
                        self.error_msg = None;
                        if self.role == RelayRole::Client {
                            events.push(RelayEvent::Packet(NetPacket::Welcome {
                                seed: self.meta.seed,
                                motd: format!("Private Server CBX-{}", self.code),
                                world_type: self.meta.world_type.clone(),
                                spawn_pos: self.meta.spawn_pos,
                            }));
                        }
                    }
                    match ctrl.event.as_deref() {
                        Some("peer_joined") => {
                            let peers = ctrl.peers.unwrap_or(self.peer_count + 1);
                            self.peer_count = peers;
                            events.push(RelayEvent::PeerJoined {
                                peer: ctrl.peer.unwrap_or_default(),
                                player_name: ctrl.player_name.unwrap_or_else(|| "Player".into()),
                                peers,
                            });
                        }
                        Some("peer_left") => {
                            let peers = ctrl.peers.unwrap_or(self.peer_count.saturating_sub(1));
                            self.peer_count = peers;
                            events.push(RelayEvent::PeerLeft {
                                peer: ctrl.peer.unwrap_or_default(),
                                peers,
                            });
                        }
                        Some("room_closed") => {
                            self.ready = false;
                            events.push(RelayEvent::RoomClosed);
                        }
                        _ => {}
                    }
                }
            }
        }
        events
    }
}

impl Drop for WsRelayClient {
    fn drop(&mut self) {
        let pname = self.player_name.clone();
        self.send_leave(&pname);
        self.ws.set_onopen(None);
        self.ws.set_onmessage(None);
        self.ws.set_onerror(None);
        self.ws.set_onclose(None);
    }
}
