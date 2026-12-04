use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::io::ErrorKind;
#[cfg(not(target_arch = "wasm32"))]
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use web_time::Instant;

use crate::network::protocol::{NetPacket, RemotePlayerState, SyncedMobState};
use crate::world::dimension::DimensionId;

pub const DEFAULT_RELAY_ADDR: &str = "192.168.0.146:30000";
pub const DEFAULT_RELAY_SECRET: &str = "";
pub const RELAY_KEEPALIVE_INTERVAL: Duration = Duration::from_secs(5);
const RELAY_CONTROL_TIMEOUT: Duration = Duration::from_millis(1200);
#[cfg(not(target_arch = "wasm32"))]
const RELAY_CONTROL_RETRIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayRole {
    Host,
    Client,
}

#[derive(Debug, Clone, Default)]
pub struct RelayRoomMeta {
    pub seed: u64,
    pub world_type: String,
    pub spawn_pos: Option<[f32; 3]>,
    pub host_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct PrivateServerSessionInfo {
    pub active: bool,
    pub role: Option<RelayRole>,
    pub room_code: String,
    pub relay_addr: String,
    pub peer_count: usize,
    pub connecting: bool,
    pub status_msg: String,
    pub error_msg: Option<String>,
}

#[derive(Debug, Clone)]
pub enum RelayEvent {
    Packet(NetPacket),
    PeerJoined {
        peer: String,
        player_name: String,
        peers: usize,
    },
    PeerLeft {
        peer: String,
        peers: usize,
    },
    RoomClosed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", content = "d")]
pub enum RelayPayload {
    Welcome {
        seed: u64,
        motd: String,
        world_type: String,
        spawn_pos: Option<[f32; 3]>,
    },
    Move {
        player_name: String,
        x: f32,
        y: f32,
        z: f32,
        yaw: f32,
        pitch: f32,
        swinging: bool,
        sneaking: bool,
        sprinting: bool,
        held_item: String,
        #[serde(default)]
        dimension: DimensionId,
    },
    Block {
        x: i32,
        y: i32,
        z: i32,
        node_name: String,
        param1: u8,
        param2: u8,
        #[serde(default)]
        dimension: DimensionId,
    },
    BossState {
        #[serde(default)]
        dimension: DimensionId,
        boss_name: String,
        hp: i32,
        max_hp: i32,
        x: f32,
        y: f32,
        z: f32,
        yaw: f32,
        phase: u8,
        defeated: bool,
    },
    CrystalDestroyed {
        pillar_idx: u8,
    },
    MobSnapshot {
        #[serde(default)]
        dimension: DimensionId,
        mobs: Vec<SyncedMobState>,
    },
    Chat {
        sender: String,
        message: String,
    },
    Leave {
        player_name: String,
    },
}

impl RelayPayload {
    pub fn into_net_packet(self) -> NetPacket {
        match self {
            Self::Welcome {
                seed,
                motd,
                world_type,
                spawn_pos,
            } => NetPacket::Welcome {
                seed,
                motd,
                world_type,
                spawn_pos,
            },
            Self::Move {
                player_name,
                x,
                y,
                z,
                yaw,
                pitch,
                swinging,
                sneaking,
                sprinting,
                held_item,
                dimension,
            } => NetPacket::PlayerMove {
                player_name,
                x,
                y,
                z,
                yaw,
                pitch,
                swinging,
                sneaking,
                sprinting,
                held_item,
                dimension,
            },
            Self::Block {
                x,
                y,
                z,
                node_name,
                param1,
                param2,
                dimension,
            } => NetPacket::BlockEdit {
                x,
                y,
                z,
                node_name,
                param1,
                param2,
                dimension,
            },
            Self::BossState {
                dimension,
                boss_name,
                hp,
                max_hp,
                x,
                y,
                z,
                yaw,
                phase,
                defeated,
            } => NetPacket::BossState {
                dimension,
                boss_name,
                hp,
                max_hp,
                x,
                y,
                z,
                yaw,
                phase,
                defeated,
            },
            Self::CrystalDestroyed { pillar_idx } => NetPacket::CrystalDestroyed { pillar_idx },
            Self::MobSnapshot { dimension, mobs } => NetPacket::MobSnapshot { dimension, mobs },
            Self::Chat { sender, message } => NetPacket::Chat { sender, message },
            Self::Leave { player_name } => NetPacket::PlayerLeave { player_name },
        }
    }
}

pub fn normalize_room_code(raw: &str) -> Result<String> {
    let trimmed = raw.trim().to_ascii_uppercase();
    let code = trimmed.strip_prefix("CBX-").unwrap_or(&trimmed).trim();
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("Invalid room code '{raw}' (expected 6-char hex or CBX-XXXXXX)");
    }
    Ok(code.to_string())
}

pub fn format_relay_invite(addr: &str, code: &str) -> String {
    let clean_addr = addr.trim();
    let clean_code = code
        .trim()
        .to_ascii_uppercase()
        .strip_prefix("CBX-")
        .unwrap_or(code.trim())
        .to_ascii_uppercase();
    format!("{clean_addr}#CBX-{clean_code}")
}

/// Parses `<host>:<port>#CBX-<CODE>` or `ws(s)://...#CBX-<CODE>`, returning `(endpoint, 6HEX)`.
pub fn parse_relay_invite(input: &str) -> Result<(String, String)> {
    let trimmed = input.trim();
    let Some((addr_part, code_part)) = trimmed.split_once('#') else {
        bail!("Invite must be formatted as <host>:<port>#CBX-<CODE>");
    };
    let code = normalize_room_code(code_part)?;
    let addr_clean = addr_part.trim();
    if addr_clean.is_empty() {
        bail!("Missing relay host in invite code");
    }
    let lower = addr_clean.to_ascii_lowercase();
    if lower.starts_with("ws://") || lower.starts_with("wss://") {
        return Ok((addr_clean.trim_end_matches('/').to_string(), code));
    }
    let formatted_addr = if let Some((h, p_str)) = addr_clean.rsplit_once(':') {
        let host = h.trim();
        let port: u16 = p_str.trim().parse()?;
        if host.is_empty() || port == 0 {
            bail!("Invalid relay host or port in invite");
        }
        format!("{host}:{port}")
    } else {
        format!("{addr_clean}:30000")
    };
    Ok((formatted_addr, code))
}

pub fn encode_relay_frame(code: &str, payload: &[u8]) -> Result<Vec<u8>> {
    let clean = normalize_room_code(code)?;
    let mut out = Vec::with_capacity(9 + payload.len());
    out.extend_from_slice(b"R|");
    out.extend_from_slice(clean.as_bytes());
    out.push(b'|');
    out.extend_from_slice(payload);
    Ok(out)
}

pub fn decode_relay_frame(datagram: &[u8]) -> Option<&[u8]> {
    datagram.strip_prefix(b"D|")
}

static NONCE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn generate_client_nonce() -> String {
    let seq = NONCE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"cubex-nonce-v1");
    hasher.update(&seq.to_le_bytes());
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            hasher.update(&d.as_nanos().to_le_bytes());
        }
        hasher.update(&std::process::id().to_le_bytes());
    }
    #[cfg(target_arch = "wasm32")]
    {
        hasher.update(&js_sys::Date::now().to_le_bytes());
        hasher.update(&js_sys::Math::random().to_le_bytes());
    }
    hex::encode(hasher.finalize().as_bytes())
}

pub fn derive_hmac_session_key(
    server_nonce: &str,
    client_nonce: &str,
    code_or_secret: &str,
    pubkey_hex: &str,
) -> [u8; 32] {
    let material = format!(
        "cubex-hmac-v1|{server_nonce}|{client_nonce}|{code_or_secret}|{pubkey_hex}"
    );
    *blake3::hash(material.as_bytes()).as_bytes()
}

#[derive(Debug, Default, Clone)]
pub struct ReplayWindow {
    max_seq: u64,
    bitmap: u64,
    seen_any: bool,
}

impl ReplayWindow {
    pub fn check_and_accept(&mut self, seq: u64) -> bool {
        if seq == 0 {
            return false;
        }
        if !self.seen_any {
            self.seen_any = true;
            self.max_seq = seq;
            self.bitmap = 1;
            return true;
        }
        if seq > self.max_seq {
            let delta = seq - self.max_seq;
            if delta >= 64 {
                self.bitmap = 1;
            } else {
                self.bitmap = (self.bitmap << delta) | 1;
            }
            self.max_seq = seq;
            return true;
        }
        let offset = self.max_seq - seq;
        if offset >= 64 {
            return false;
        }
        let bit = 1u64 << offset;
        if (self.bitmap & bit) != 0 {
            return false;
        }
        self.bitmap |= bit;
        true
    }
}

pub fn compute_hmac_tag(key: &[u8; 32], domain: &[u8], seq: u64, payload: &[u8]) -> [u8; 32] {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC key must be 32 bytes");
    mac.update(domain);
    mac.update(&seq.to_le_bytes());
    mac.update(payload);
    let out = mac.finalize().into_bytes();
    let mut tag = [0u8; 32];
    tag.copy_from_slice(&out);
    tag
}

pub fn verify_hmac_tag(
    key: &[u8; 32],
    domain: &[u8],
    seq: u64,
    payload: &[u8],
    tag: &[u8],
) -> bool {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    if tag.len() != 32 {
        return false;
    }
    let mut mac =
        <Hmac<Sha256> as Mac>::new_from_slice(key).expect("HMAC key must be 32 bytes");
    mac.update(domain);
    mac.update(&seq.to_le_bytes());
    mac.update(payload);
    mac.verify_slice(tag).is_ok()
}

pub fn encode_hmac_relay_frame(
    code: &str,
    key: &[u8; 32],
    seq: u64,
    payload: &[u8],
) -> Result<Vec<u8>> {
    let clean = normalize_room_code(code)?;
    let tag = compute_hmac_tag(key, b"C2S|", seq, payload);
    let mut out = Vec::with_capacity(9 + 8 + 32 + payload.len());
    out.extend_from_slice(b"S|");
    out.extend_from_slice(clean.as_bytes());
    out.push(b'|');
    out.extend_from_slice(&seq.to_le_bytes());
    out.extend_from_slice(&tag);
    out.extend_from_slice(payload);
    Ok(out)
}

pub fn decode_hmac_relay_frame<'a>(
    datagram: &'a [u8],
    key: &[u8; 32],
    replay: &mut ReplayWindow,
) -> Option<&'a [u8]> {
    let rest = datagram.strip_prefix(b"DS|")?;
    if rest.len() < 40 {
        return None;
    }
    let (seq_bytes, tag_and_payload) = rest.split_at(8);
    let (tag, payload) = tag_and_payload.split_at(32);
    let seq = u64::from_le_bytes(seq_bytes.try_into().ok()?);
    if !verify_hmac_tag(key, b"S2C|", seq, payload, tag) {
        return None;
    }
    if !replay.check_and_accept(seq) {
        return None;
    }
    Some(payload)
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Deserialize)]
struct ControlReply {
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
    pong: Option<bool>,
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_udp_addr(addr_str: &str) -> Result<SocketAddr> {
    let trimmed = addr_str.trim();
    let normalized = if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("{trimmed}:30000")
    };
    let mut addrs = normalized.to_socket_addrs()?;
    addrs
        .find(|a| a.is_ipv4())
        .or_else(|| normalized.to_socket_addrs().ok().and_then(|mut it| it.next()))
        .ok_or_else(|| anyhow::anyhow!("Could not resolve relay address '{normalized}'"))
}

#[cfg(not(target_arch = "wasm32"))]
pub struct UdpRelayClient {
    pub role: RelayRole,
    pub code: String,
    pub relay_addr: String,
    pub meta: RelayRoomMeta,
    pub peer_count: usize,
    socket: UdpSocket,
    remote_addr: SocketAddr,
    last_ping: Instant,
    player_name: String,
    left_sent: bool,
    hmac_key: Option<[u8; 32]>,
    tx_seq: std::sync::atomic::AtomicU64,
    rx_replay: ReplayWindow,
}

#[cfg(not(target_arch = "wasm32"))]
impl UdpRelayClient {
    fn send_control_and_wait(
        socket: &UdpSocket,
        remote: SocketAddr,
        req_json: &serde_json::Value,
    ) -> Result<ControlReply> {
        let bytes = serde_json::to_vec(req_json)?;
        let mut buf = [0u8; 4096];
        socket.set_read_timeout(Some(RELAY_CONTROL_TIMEOUT))?;
        let mut last_err: Option<anyhow::Error> = None;

        for _attempt in 0..RELAY_CONTROL_RETRIES {
            if let Err(e) = socket.send_to(&bytes, remote) {
                last_err = Some(e.into());
                continue;
            }
            match socket.recv_from(&mut buf) {
                Ok((n, _from)) => {
                    let parsed: ControlReply = serde_json::from_slice(&buf[..n])?;
                    return Ok(parsed);
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    last_err = Some(anyhow::anyhow!("Relay timed out waiting for response"));
                }
                Err(e) => {
                    last_err = Some(e.into());
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow::anyhow!("Relay request failed")))
    }

    pub fn create_room(
        relay_addr: &str,
        secret: &str,
        room_password: &str,
        player_name: &str,
        meta: RelayRoomMeta,
    ) -> Result<Self> {
        Self::create_room_with_auth(relay_addr, secret, room_password, player_name, meta, None)
    }

    pub fn create_room_with_auth(
        relay_addr: &str,
        secret: &str,
        room_password: &str,
        player_name: &str,
        meta: RelayRoomMeta,
        cubex_token: Option<&crate::network::auth_client::CubexToken>,
    ) -> Result<Self> {
        let remote = resolve_udp_addr(relay_addr)?;
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        let client_nonce = generate_client_nonce();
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
        let reply = Self::send_control_and_wait(&socket, remote, &req)?;
        if reply.ok != Some(true) {
            bail!(
                "Relay rejected room creation: {}",
                reply.error.unwrap_or_else(|| "unknown error".into())
            );
        }
        let code = normalize_room_code(
            reply
                .code
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("Relay did not return room code"))?,
        )?;
        let hmac_key = reply
            .server_nonce
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|sn| {
                let pubkey = cubex_token.map(|t| t.pubkey.as_str()).unwrap_or("anon");
                derive_hmac_session_key(sn, &client_nonce, &code, pubkey)
            });
        socket.set_nonblocking(true)?;
        Ok(Self {
            role: RelayRole::Host,
            code,
            relay_addr: relay_addr.trim().to_string(),
            meta,
            peer_count: 0,
            socket,
            remote_addr: remote,
            last_ping: Instant::now(),
            player_name: player_name.to_string(),
            left_sent: false,
            hmac_key,
            tx_seq: std::sync::atomic::AtomicU64::new(1),
            rx_replay: ReplayWindow::default(),
        })
    }

    pub fn join_room(
        relay_addr: &str,
        code: &str,
        room_password: &str,
        player_name: &str,
    ) -> Result<(Self, RelayRoomMeta)> {
        Self::join_room_with_auth(relay_addr, code, room_password, player_name, None)
    }

    pub fn join_room_with_auth(
        relay_addr: &str,
        code: &str,
        room_password: &str,
        player_name: &str,
        cubex_token: Option<&crate::network::auth_client::CubexToken>,
    ) -> Result<(Self, RelayRoomMeta)> {
        let clean_code = normalize_room_code(code)?;
        let remote = resolve_udp_addr(relay_addr)?;
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        let client_nonce = generate_client_nonce();
        let mut req = serde_json::json!({
            "action": "join_room",
            "code": clean_code,
            "room_password": room_password,
            "player_name": player_name,
            "client_nonce": client_nonce,
        });
        if let Some(tok) = cubex_token {
            req["cubex_token"] = serde_json::to_value(tok)?;
        }
        let reply = Self::send_control_and_wait(&socket, remote, &req)?;
        if reply.ok != Some(true) {
            bail!(
                "Failed to join room: {}",
                reply.error.unwrap_or_else(|| "unknown error".into())
            );
        }
        let hmac_key = reply
            .server_nonce
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|sn| {
                let pubkey = cubex_token.map(|t| t.pubkey.as_str()).unwrap_or("anon");
                derive_hmac_session_key(sn, &client_nonce, &clean_code, pubkey)
            });
        let meta = RelayRoomMeta {
            seed: reply.seed.unwrap_or(1337),
            world_type: reply.world_type.unwrap_or_else(|| "default".into()),
            spawn_pos: reply.spawn_pos,
            host_name: reply.host_name.unwrap_or_else(|| "Host".into()),
        };
        socket.set_nonblocking(true)?;
        let client = Self {
            role: RelayRole::Client,
            code: clean_code,
            relay_addr: relay_addr.trim().to_string(),
            meta: meta.clone(),
            peer_count: 1,
            socket,
            remote_addr: remote,
            last_ping: Instant::now(),
            player_name: player_name.to_string(),
            left_sent: false,
            hmac_key,
            tx_seq: std::sync::atomic::AtomicU64::new(1),
            rx_replay: ReplayWindow::default(),
        };
        Ok((client, meta))
    }

    fn send_json_nonblocking(&self, value: &serde_json::Value) {
        if let Ok(raw) = serde_json::to_vec(value) {
            let _ = self.socket.send_to(&raw, self.remote_addr);
        }
    }

    pub fn send_payload(&self, payload: &RelayPayload) {
        let Ok(json) = serde_json::to_vec(payload) else {
            return;
        };
        let frame_res = if let Some(ref key) = self.hmac_key {
            let seq = self.tx_seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            encode_hmac_relay_frame(&self.code, key, seq, &json)
        } else {
            encode_relay_frame(&self.code, &json)
        };
        if let Ok(frame) = frame_res {
            let _ = self.socket.send_to(&frame, self.remote_addr);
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
        x: i32,
        y: i32,
        z: i32,
        node_name: &str,
        param1: u8,
        param2: u8,
    ) {
        self.send_block_edit_in_dim(DimensionId::Overworld, x, y, z, node_name, param1, param2);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn send_block_edit_in_dim(
        &self,
        dimension: DimensionId,
        x: i32,
        y: i32,
        z: i32,
        node_name: &str,
        param1: u8,
        param2: u8,
    ) {
        self.send_payload(&RelayPayload::Block {
            x,
            y,
            z,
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

    pub fn update_room_meta(&mut self, meta: RelayRoomMeta) {
        self.meta = meta.clone();
        if self.role == RelayRole::Host {
            self.send_json_nonblocking(&serde_json::json!({
                "action": "update_room",
                "code": self.code,
                "seed": meta.seed,
                "world_type": meta.world_type,
                "spawn_pos": meta.spawn_pos,
                "player_name": meta.host_name,
            }));
        }
    }

    pub fn send_leave(&mut self, player_name: &str) {
        if self.left_sent {
            return;
        }
        self.left_sent = true;
        self.send_payload(&RelayPayload::Leave {
            player_name: player_name.to_string(),
        });
        self.send_json_nonblocking(&serde_json::json!({
            "action": "leave_room",
            "code": self.code,
        }));
    }

    /// Sends 5-second keepalives and drains all non-blocking UDP frames/events.
    pub fn poll(&mut self) -> Vec<RelayEvent> {
        if self.last_ping.elapsed() >= RELAY_KEEPALIVE_INTERVAL {
            self.last_ping = Instant::now();
            self.send_json_nonblocking(&serde_json::json!({
                "action": "ping",
                "code": self.code,
            }));
        }

        let mut events = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, _src)) => {
                    let pkt = &buf[..n];
                    let decoded = if let Some(ref key) = self.hmac_key {
                        decode_hmac_relay_frame(pkt, key, &mut self.rx_replay)
                    } else {
                        decode_relay_frame(pkt)
                    };
                    if let Some(payload_bytes) = decoded {
                        if let Ok(rp) = serde_json::from_slice::<RelayPayload>(payload_bytes) {
                            events.push(RelayEvent::Packet(rp.into_net_packet()));
                        }
                    } else if pkt.starts_with(b"{") {
                        if let Ok(ctrl) = serde_json::from_slice::<ControlReply>(pkt) {
                            match ctrl.event.as_deref() {
                                Some("peer_joined") => {
                                    let peers = ctrl.peers.unwrap_or(self.peer_count + 1);
                                    self.peer_count = peers;
                                    events.push(RelayEvent::PeerJoined {
                                        peer: ctrl.peer.unwrap_or_default(),
                                        player_name: ctrl
                                            .player_name
                                            .unwrap_or_else(|| "Player".into()),
                                        peers,
                                    });
                                }
                                Some("peer_left") => {
                                    let peers = ctrl.peers.unwrap_or(0);
                                    self.peer_count = peers;
                                    events.push(RelayEvent::PeerLeft {
                                        peer: ctrl.peer.unwrap_or_default(),
                                        peers,
                                    });
                                }
                                Some("room_closed") => {
                                    events.push(RelayEvent::RoomClosed);
                                }
                                _ => {
                                    if ctrl.pong == Some(true) {
                                        if let Some(p) = ctrl.peers {
                                            if self.role == RelayRole::Host {
                                                self.peer_count = p;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    break;
                }
                Err(_) => break,
            }
        }
        events
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for UdpRelayClient {
    fn drop(&mut self) {
        let pname = self.player_name.clone();
        self.send_leave(&pname);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    #[test]
    fn relay_invite_parse_and_format_roundtrip() {
        let formatted = format_relay_invite("192.168.0.146:30000", "a1b2c3");
        assert_eq!(formatted, "192.168.0.146:30000#CBX-A1B2C3");

        let (addr, code) = parse_relay_invite("friends.ply.gg:41234#CBX-a1b2c3").unwrap();
        assert_eq!(addr, "friends.ply.gg:41234");
        assert_eq!(code, "A1B2C3");

        let (addr2, code2) = parse_relay_invite("192.168.0.146#ff0011").unwrap();
        assert_eq!(addr2, "192.168.0.146:30000");
        assert_eq!(code2, "FF0011");

        let (ws_addr, ws_code) = parse_relay_invite("ws://192.168.0.146:8080#CBX-a1b2c3").unwrap();
        assert_eq!(ws_addr, "ws://192.168.0.146:8080");
        assert_eq!(ws_code, "A1B2C3");

        let (wss_addr, wss_code) = parse_relay_invite("wss://relay.example.com/ws/#CBX-00ffaa").unwrap();
        assert_eq!(wss_addr, "wss://relay.example.com/ws");
        assert_eq!(wss_code, "00FFAA");

        assert!(parse_relay_invite("192.168.0.146:30000").is_err());
        assert!(parse_relay_invite("192.168.0.146:30000#CBX-ZZZZZZ").is_err());
    }

    #[test]
    fn relay_binary_framing_roundtrip() {
        let frame = encode_relay_frame("cbx-deadbe", b"hello").unwrap();
        assert_eq!(&frame, b"R|DEADBE|hello");
        let relayed = [&b"D|"[..], &frame[9..]].concat();
        assert_eq!(decode_relay_frame(&relayed), Some(&b"hello"[..]));
        assert_eq!(decode_relay_frame(b"X|nope"), None);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn udp_relay_client_create_join_and_sync_loopback() {
        let srv_sock = UdpSocket::bind("127.0.0.1:0").unwrap();
        srv_sock
            .set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let srv_addr = srv_sock.local_addr().unwrap().to_string();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();

        let handle = std::thread::spawn(move || {
            let mut host: Option<SocketAddr> = None;
            let mut clients: Vec<SocketAddr> = Vec::new();
            let mut meta: HashMap<String, serde_json::Value> = HashMap::new();
            let mut buf = [0u8; 4096];
            while !stop_bg.load(Ordering::Relaxed) {
                let Ok((n, src)) = srv_sock.recv_from(&mut buf) else {
                    continue;
                };
                let pkt = &buf[..n];
                if pkt.len() >= 9 && &pkt[..2] == b"R|" && pkt[8] == b'|' {
                    let out = [&b"D|"[..], &pkt[9..]].concat();
                    if Some(src) == host {
                        for c in &clients {
                            let _ = srv_sock.send_to(&out, c);
                        }
                    } else if let Some(h) = host {
                        let _ = srv_sock.send_to(&out, h);
                    }
                    continue;
                }
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(pkt) {
                    match v.get("action").and_then(|a| a.as_str()) {
                        Some("create_room") => {
                            if v.get("secret").and_then(|s| s.as_str()) != Some("test-room-secret")
                            {
                                let _ = srv_sock.send_to(br#"{"ok":false,"error":"invalid_secret"}"#, src);
                            } else {
                                host = Some(src);
                                meta.insert("seed".into(), v["seed"].clone());
                                let _ = srv_sock.send_to(br#"{"ok":true,"code":"CAFE42"}"#, src);
                            }
                        }
                        Some("join_room") => {
                            clients.push(src);
                            let reply = serde_json::json!({
                                "ok": true,
                                "code": "CAFE42",
                                "seed": meta.get("seed").cloned().unwrap_or(serde_json::json!(1337)),
                                "world_type": "default",
                                "host_name": "HostPlayer"
                            });
                            let _ = srv_sock.send_to(reply.to_string().as_bytes(), src);
                            if let Some(h) = host {
                                let _ = srv_sock.send_to(
                                    br#"{"event":"peer_joined","code":"CAFE42","peer":"127.0.0.1","player_name":"Friend","peers":1}"#,
                                    h,
                                );
                            }
                        }
                        Some("ping") => {
                            let _ = srv_sock.send_to(br#"{"ok":true,"pong":true,"peers":1}"#, src);
                        }
                        _ => {}
                    }
                }
            }
        });

        // Wrong secret rejected
        assert!(UdpRelayClient::create_room(
            &srv_addr,
            "wrong",
            "",
            "Host",
            RelayRoomMeta::default()
        )
        .is_err());

        let mut host = UdpRelayClient::create_room(
            &srv_addr,
            "test-room-secret",
            "pass",
            "HostPlayer",
            RelayRoomMeta {
                seed: 9001,
                world_type: "default".into(),
                spawn_pos: Some([1.0, 20.0, 2.0]),
                host_name: "HostPlayer".into(),
            },
        )
        .unwrap();
        assert_eq!(host.code, "CAFE42");

        let (mut client, meta) =
            UdpRelayClient::join_room(&srv_addr, "CBX-CAFE42", "pass", "Friend").unwrap();
        assert_eq!(meta.seed, 9001);

        host.send_player_move(&RemotePlayerState {
            player_name: "HostPlayer".into(),
            x: 10.0,
            y: 64.0,
            z: -5.0,
            yaw: 1.0,
            pitch: 0.2,
            swinging: false,
            sneaking: false,
            sprinting: true,
            held_item: "default:pick_stone".into(),
            dimension: DimensionId::Overworld,
        });
        client.send_block_edit(3, 65, -2, "mcl_core:stone", 15, 0);

        std::thread::sleep(Duration::from_millis(60));
        let host_ev = host.poll();
        let cli_ev = client.poll();
        assert!(host_ev.iter().any(|e| matches!(
            e,
            RelayEvent::Packet(NetPacket::BlockEdit { x: 3, y: 65, z: -2, .. })
        )));
        assert!(cli_ev.iter().any(|e| matches!(
            e,
            RelayEvent::Packet(NetPacket::PlayerMove { player_name, .. }) if player_name == "HostPlayer"
        )));

        stop.store(true, Ordering::Relaxed);
        let _ = handle.join();
    }

    #[test]
    fn relay_payload_cross_dimension_boss_crystal_roundtrip() {
        let p_block = RelayPayload::Block {
            x: 1,
            y: 57,
            z: 2,
            node_name: "cubex:end_exit_portal".into(),
            param1: 15,
            param2: 0,
            dimension: DimensionId::End,
        };
        let dec: RelayPayload =
            serde_json::from_slice(&serde_json::to_vec(&p_block).unwrap()).unwrap();
        assert!(matches!(
            dec.into_net_packet(),
            NetPacket::BlockEdit {
                dimension: DimensionId::End,
                ..
            }
        ));

        let p_boss = RelayPayload::BossState {
            dimension: DimensionId::End,
            boss_name: "cubex:ender_dragon".into(),
            hp: 150,
            max_hp: 200,
            x: 0.5,
            y: 80.0,
            z: 0.5,
            yaw: 1.2,
            phase: 1,
            defeated: false,
        };
        let dec_b: RelayPayload =
            serde_json::from_slice(&serde_json::to_vec(&p_boss).unwrap()).unwrap();
        assert!(matches!(
            dec_b.into_net_packet(),
            NetPacket::BossState {
                dimension: DimensionId::End,
                hp: 150,
                phase: 1,
                ..
            }
        ));

        let p_crys = RelayPayload::CrystalDestroyed { pillar_idx: 3 };
        let dec_c: RelayPayload =
            serde_json::from_slice(&serde_json::to_vec(&p_crys).unwrap()).unwrap();
        assert!(matches!(
            dec_c.into_net_packet(),
            NetPacket::CrystalDestroyed { pillar_idx: 3 }
        ));
    }

    #[test]
    fn mutual_hmac_frame_signing_and_tamper_rejection() {
        let key = derive_hmac_session_key("srv_nonce_abc", "cli_nonce_xyz", "CAFE42", "pubhex");
        let payload = br#"{"t":"chat","sender":"Vortex","msg":"hello"}"#;
        let c2s = encode_hmac_relay_frame("cbx-cafe42", &key, 1, payload).unwrap();
        assert!(c2s.starts_with(b"S|CAFE42|"));
        let rest = &c2s[9..];
        let (seq_bytes, tag_and_body) = rest.split_at(8);
        let c2s_seq = u64::from_le_bytes(seq_bytes.try_into().unwrap());
        assert_eq!(c2s_seq, 1);
        let (c2s_tag, c2s_body) = tag_and_body.split_at(32);
        assert_eq!(c2s_body, payload);
        assert!(verify_hmac_tag(&key, b"C2S|", c2s_seq, c2s_body, c2s_tag));
        // Domain separation prevents reflecting C2S tag as S2C
        assert!(!verify_hmac_tag(&key, b"S2C|", c2s_seq, c2s_body, c2s_tag));

        let build_s2c = |seq: u64, body: &[u8]| -> Vec<u8> {
            let tag = compute_hmac_tag(&key, b"S2C|", seq, body);
            let mut ds = Vec::from(b"DS|".as_slice());
            ds.extend_from_slice(&seq.to_le_bytes());
            ds.extend_from_slice(&tag);
            ds.extend_from_slice(body);
            ds
        };

        let mut replay = ReplayWindow::default();
        let ds2 = build_s2c(2, payload);
        assert_eq!(decode_hmac_relay_frame(&ds2, &key, &mut replay), Some(payload.as_slice()));
        // Out-of-order earlier seq within 64-packet window accepted
        let ds1 = build_s2c(1, payload);
        assert_eq!(decode_hmac_relay_frame(&ds1, &key, &mut replay), Some(payload.as_slice()));
        // Duplicate replay of seq 2 or seq 1 rejected
        assert!(decode_hmac_relay_frame(&ds2, &key, &mut replay).is_none());
        assert!(decode_hmac_relay_frame(&ds1, &key, &mut replay).is_none());
        // Seq 0 rejected
        let ds0 = build_s2c(0, payload);
        assert!(decode_hmac_relay_frame(&ds0, &key, &mut replay).is_none());

        // Tamper one byte -> rejected
        let mut tampered = build_s2c(3, payload);
        let last = tampered.len() - 1;
        tampered[last] ^= 0x01;
        assert!(decode_hmac_relay_frame(&tampered, &key, &mut replay).is_none());
        // Rejected tamper must not advance replay window for legitimate seq 3
        let valid3 = build_s2c(3, payload);
        assert_eq!(decode_hmac_relay_frame(&valid3, &key, &mut replay), Some(payload.as_slice()));
    }
}
