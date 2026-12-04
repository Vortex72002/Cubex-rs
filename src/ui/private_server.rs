use egui::{Color32, RichText, Stroke};

use crate::config::EngineSettings;
use crate::network::relay::{
    format_relay_invite, normalize_room_code, parse_relay_invite, PrivateServerSessionInfo,
    RelayRole,
};
use crate::network::tunnel::PlayitTunnelManager;
use crate::ui::theme::{mc_button, mc_button_green, mc_button_styled, mc_button_with_sound, McTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrivateServerTab {
    #[default]
    Host,
    Join,
}

#[derive(Debug, Clone, Default)]
pub struct PrivateServerUiState {
    pub tab: PrivateServerTab,
    pub show_secret: bool,
    pub host_room_password: String,
    pub join_invite_input: String,
    pub manual_relay_addr: String,
    pub manual_room_code: String,
    pub join_room_password: String,
    pub copied_notice: Option<String>,
    pub local_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrivateServerAction {
    None,
    ApplySettings,
    InstallPlayitAgent,
    StartTunnel,
    StopTunnel,
    HostRoom {
        relay_addr: String,
        secret: String,
        room_password: String,
    },
    EnterHostedWorld,
    StopRoom,
    JoinRoom {
        relay_addr: String,
        code: String,
        room_password: String,
    },
}

#[allow(clippy::too_many_arguments)]
pub fn paint_private_server_panel(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    theme: &McTheme,
    settings: &mut EngineSettings,
    tunnel: &PlayitTunnelManager,
    relay_info: &PrivateServerSessionInfo,
    state: &mut PrivateServerUiState,
    width: f32,
    in_title_screen: bool,
) -> PrivateServerAction {
    let mut action = PrivateServerAction::None;
    let inner_w = (width - 24.0).max(300.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.set_max_width(inner_w);

        // ALPHA badge + notice banner
        egui::Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(18, 16, 12, 215))
            .stroke(Stroke::new(1.5, Color32::from_rgb(210, 145, 35)))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgb(215, 130, 20))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(255, 220, 120)))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("ALPHA FEATURE")
                                    .size(11.5)
                                    .strong()
                                    .color(Color32::BLACK),
                            );
                        });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Experimental private relay & WAN tunneling — expect rough edges while testing with friends",
                        )
                        .size(12.5)
                        .color(Color32::from_rgb(245, 220, 155)),
                    );
                });
            });

        ui.add_space(10.0);

        // Host / Join Tab Bar
        let tab_w = (inner_w - 8.0) * 0.5;
        ui.horizontal(|ui| {
            if mc_button_styled(
                ui,
                theme,
                "Host Room",
                tab_w,
                34.0,
                state.tab == PrivateServerTab::Host,
            )
            .clicked()
            {
                state.tab = PrivateServerTab::Host;
                state.local_error = None;
            }
            ui.add_space(8.0);
            if mc_button_styled(
                ui,
                theme,
                "Join Room",
                tab_w,
                34.0,
                state.tab == PrivateServerTab::Join,
            )
            .clicked()
            {
                state.tab = PrivateServerTab::Join;
                state.local_error = None;
            }
        });

        ui.add_space(10.0);

        match state.tab {
            PrivateServerTab::Host => {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 185))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(80, 80, 88)))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("iPad Relay Address:")
                                .size(13.0)
                                .color(Color32::WHITE),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut settings.relay_address)
                                    .desired_width(inner_w - 28.0)
                                    .hint_text(if cfg!(target_arch = "wasm32") {
                                        "ws://192.168.0.146:8080"
                                    } else {
                                        "192.168.0.146:30000"
                                    }),
                            )
                            .changed()
                        {
                            action = PrivateServerAction::ApplySettings;
                        }

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Auth Server URL (Optional):")
                                .size(13.0)
                                .color(Color32::WHITE),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut settings.auth_server_url)
                                    .desired_width(inner_w - 28.0)
                                    .hint_text(crate::network::auth_client::DEFAULT_AUTH_URL),
                            )
                            .changed()
                        {
                            action = PrivateServerAction::ApplySettings;
                        }

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Server Secret Key:")
                                .size(13.0)
                                .color(Color32::WHITE),
                        );
                        ui.horizontal(|ui| {
                            let eye_w = 72.0;
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut settings.relay_secret)
                                        .password(!ui_state_secret_visible(state.show_secret))
                                        .desired_width((inner_w - eye_w - 38.0).max(160.0)),
                                )
                                .changed()
                            {
                                action = PrivateServerAction::ApplySettings;
                            }
                            let lbl = if state.show_secret { "Hide" } else { "Show" };
                            if mc_button(ui, theme, lbl, eye_w, 26.0).clicked() {
                                state.show_secret = !state.show_secret;
                            }
                        });

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Room Password (Optional):")
                                .size(13.0)
                                .color(Color32::WHITE),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.host_room_password)
                                .desired_width(inner_w - 28.0)
                                .hint_text("Leave blank for no room password"),
                        );
                    });

                ui.add_space(10.0);

                // Built-in playit.gg Tunnel Agent Box (desktop) / WebSocket Relay info (wasm32)
                let st = tunnel.status.lock().clone();
                #[cfg(target_arch = "wasm32")]
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(10, 14, 20, 195))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(75, 95, 115)))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Browser WebSocket Relay Bridge")
                                .size(14.0)
                                .strong()
                                .color(Color32::from_rgb(120, 210, 255)),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "WebAssembly clients connect to the iPad Air 2 WebSocket bridge (ws://192.168.0.146:8080 on HTTP LAN, or wss://<domain> over HTTPS) and share the same rooms as desktop UDP players.",
                            )
                            .size(11.5)
                            .color(Color32::from_rgb(205, 215, 225)),
                        );
                    });

                #[cfg(not(target_arch = "wasm32"))]
                {
                let has_bin = tunnel.has_binary();
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(10, 14, 20, 195))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(75, 95, 115)))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new("WAN Friends Tunnel (playit.gg)")
                                    .size(14.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(200, 120, 20))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("ALPHA")
                                            .size(10.0)
                                            .strong()
                                            .color(Color32::BLACK),
                                    );
                                });
                        });
                        ui.add_space(6.0);

                        if !has_bin && !st.installing {
                            ui.label(
                                RichText::new("playit.gg tunnel agent not found on this machine.")
                                    .size(12.0)
                                    .color(Color32::LIGHT_GRAY),
                            );
                            ui.add_space(4.0);
                            if mc_button_green(
                                ui,
                                theme,
                                "Install playit.gg Tunnel Agent",
                                inner_w - 28.0,
                                36.0,
                            )
                            .clicked()
                            {
                                action = PrivateServerAction::InstallPlayitAgent;
                            }
                        } else if st.installing {
                            let _ = mc_button_with_sound(
                                ui,
                                theme,
                                "Downloading playit.gg Tunnel Agent...",
                                inner_w - 28.0,
                                36.0,
                                false,
                                false,
                                None,
                            );
                        } else {
                            let wan_lbl = if st.running {
                                "Public WAN Tunnel (playit.gg) [ALPHA]: ON"
                            } else {
                                "Public WAN Tunnel (playit.gg) [ALPHA]: OFF"
                            };
                            if mc_button_styled(
                                ui,
                                theme,
                                wan_lbl,
                                inner_w - 28.0,
                                36.0,
                                st.running,
                            )
                            .clicked()
                            {
                                action = if st.running {
                                    PrivateServerAction::StopTunnel
                                } else {
                                    PrivateServerAction::StartTunnel
                                };
                            }
                        }

                        if let Some(ref err) = st.install_error {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("Install error: {err}"))
                                    .size(12.0)
                                    .color(Color32::from_rgb(255, 110, 110)),
                            );
                        }

                        if !st.public_address.is_empty() {
                            ui.add_space(6.0);
                            egui::Frame::NONE
                                .fill(Color32::from_rgb(22, 74, 30))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(85, 230, 100)))
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "WAN Tunnel Online: {}",
                                            st.public_address
                                        ))
                                        .size(13.0)
                                        .strong()
                                        .color(Color32::from_rgb(130, 255, 145)),
                                    );
                                });
                        } else if !st.claim_url.is_empty() {
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if mc_button_green(
                                    ui,
                                    theme,
                                    "Link playit.gg Account",
                                    210.0,
                                    32.0,
                                )
                                .clicked()
                                {
                                    ctx.open_url(egui::OpenUrl::new_tab(st.claim_url.clone()));
                                }
                                if mc_button(ui, theme, "Copy URL", 110.0, 32.0).clicked() {
                                    ctx.copy_text(st.claim_url.clone());
                                    state.copied_notice =
                                        Some("Copied playit.gg claim link to clipboard!".into());
                                }
                            });
                            ui.label(
                                RichText::new(&st.claim_url)
                                    .size(11.5)
                                    .monospace()
                                    .color(Color32::from_rgb(255, 200, 110)),
                            );
                        } else if st.running {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(&st.status_text)
                                    .size(12.0)
                                    .color(Color32::from_rgb(220, 230, 150)),
                            );
                        }

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "Point your playit.gg UDP tunnel target to {}",
                                settings.relay_address.trim()
                            ))
                            .size(11.5)
                            .color(Color32::GRAY),
                        );
                    });
                }

                ui.add_space(10.0);

                // Room Host Controls & Combined Invite Box
                if relay_info.active && relay_info.role == Some(RelayRole::Host) {
                    let invite_addr = if !st.public_address.is_empty() {
                        st.public_address.clone()
                    } else {
                        relay_info.relay_addr.clone()
                    };
                    let combined_invite = format_relay_invite(&invite_addr, &relay_info.room_code);

                    egui::Frame::NONE
                        .fill(Color32::from_rgb(16, 40, 22))
                        .stroke(Stroke::new(1.5, Color32::from_rgb(90, 215, 110)))
                        .inner_margin(egui::Margin::same(12))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Room Active: CBX-{}  |  Friends Connected: {}",
                                    relay_info.room_code, relay_info.peer_count
                                ))
                                .size(14.0)
                                .strong()
                                .color(Color32::from_rgb(140, 255, 150)),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!("Invite Code: {combined_invite}"))
                                    .size(14.0)
                                    .monospace()
                                    .color(Color32::from_rgb(255, 250, 140)),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                if mc_button_green(ui, theme, "Copy Invite", 160.0, 34.0).clicked() {
                                    ctx.copy_text(combined_invite.clone());
                                    state.copied_notice = Some(format!(
                                        "Copied invite: {combined_invite}"
                                    ));
                                }
                                if in_title_screen
                                    && mc_button_green(
                                        ui,
                                        theme,
                                        "Enter Hosted World",
                                        190.0,
                                        34.0,
                                    )
                                    .clicked()
                                {
                                    action = PrivateServerAction::EnterHostedWorld;
                                }
                                if mc_button(ui, theme, "Stop Private Room", 170.0, 34.0).clicked()
                                {
                                    action = PrivateServerAction::StopRoom;
                                }
                            });
                        });
                } else if relay_info.connecting {
                    let _ = mc_button_with_sound(
                        ui,
                        theme,
                        "Creating Private Room on Relay...",
                        inner_w,
                        40.0,
                        false,
                        false,
                        None,
                    );
                } else if mc_button_green(ui, theme, "Host Private Room", inner_w, 40.0).clicked()
                {
                    state.local_error = None;
                    let addr = settings.relay_address.trim().to_string();
                    if addr.is_empty() {
                        state.local_error = Some("Enter an iPad relay address (host:port)".into());
                    } else {
                        action = PrivateServerAction::HostRoom {
                            relay_addr: addr,
                            secret: settings.relay_secret.clone(),
                            room_password: state.host_room_password.clone(),
                        };
                    }
                }
            }
            PrivateServerTab::Join => {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 185))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(80, 80, 88)))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(
                                "Paste Invite Code (CBX-<CODE> or <host>:<port>#CBX-<CODE>):",
                            )
                            .size(13.5)
                            .strong()
                            .color(Color32::WHITE),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.join_invite_input)
                                .desired_width(inner_w - 28.0)
                                .hint_text("CBX-A1B2C3  or  host:port#CBX-A1B2C3"),
                        );

                        if !state.join_invite_input.trim().is_empty() {
                            match parse_relay_invite(&state.join_invite_input) {
                                Ok((addr, code)) => {
                                    ui.label(
                                        RichText::new(format!(
                                            "Parsed Invite -> Relay: {addr}  |  Room: CBX-{code}"
                                        ))
                                        .size(12.0)
                                        .color(Color32::from_rgb(130, 245, 145)),
                                    );
                                }
                                Err(e) => {
                                    let bare = state.join_invite_input.trim().trim_start_matches('#');
                                    if let Ok(code) = normalize_room_code(bare) {
                                        let mode_txt = if !settings.auth_server_url.trim().is_empty() {
                                            "Auth Directory Lookup"
                                        } else {
                                            "Default Relay"
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "{mode_txt} -> Room: CBX-{code}"
                                            ))
                                            .size(12.0)
                                            .color(Color32::from_rgb(130, 245, 145)),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(format!("Invite format: {e}"))
                                                .size(12.0)
                                                .color(Color32::from_rgb(255, 185, 95)),
                                        );
                                    }
                                }
                            }
                        }

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Or Enter Relay Address + Room Code Manually:")
                                .size(12.0)
                                .color(Color32::LIGHT_GRAY),
                        );
                        let half_w = ((inner_w - 36.0) * 0.5).max(120.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.manual_relay_addr)
                                    .desired_width(half_w)
                                    .hint_text(if cfg!(target_arch = "wasm32") {
                                        "ws://192.168.0.146:8080"
                                    } else {
                                        "192.168.0.146:30000"
                                    }),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut state.manual_room_code)
                                    .desired_width(half_w)
                                    .hint_text("CBX-A1B2C3"),
                            );
                        });

                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Room Password (Optional):")
                                .size(13.0)
                                .color(Color32::WHITE),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut state.join_room_password)
                                .desired_width(inner_w - 28.0)
                                .hint_text("Leave blank if room has no password"),
                        );

                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Auth Server URL (Optional):")
                                .size(13.0)
                                .color(Color32::WHITE),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut settings.auth_server_url)
                                    .desired_width(inner_w - 28.0)
                                    .hint_text(crate::network::auth_client::DEFAULT_AUTH_URL),
                            )
                            .changed()
                        {
                            action = PrivateServerAction::ApplySettings;
                        }
                    });

                ui.add_space(10.0);

                if relay_info.active && relay_info.role == Some(RelayRole::Client) {
                    if mc_button(
                        ui,
                        theme,
                        &format!("Leave Private Room (CBX-{})", relay_info.room_code),
                        inner_w,
                        40.0,
                    )
                    .clicked()
                    {
                        action = PrivateServerAction::StopRoom;
                    }
                } else if relay_info.connecting {
                    let _ = mc_button_with_sound(
                        ui,
                        theme,
                        "Joining Private Room...",
                        inner_w,
                        40.0,
                        false,
                        false,
                        None,
                    );
                } else if mc_button_green(ui, theme, "Join", inner_w, 40.0).clicked() {
                    state.local_error = None;
                    let invite_txt = state.join_invite_input.trim();
                    if !invite_txt.is_empty() {
                        match parse_relay_invite(invite_txt) {
                            Ok((relay_addr, code)) => {
                                action = PrivateServerAction::JoinRoom {
                                    relay_addr,
                                    code,
                                    room_password: state.join_room_password.clone(),
                                };
                            }
                            Err(e) => {
                                let bare = invite_txt.trim_start_matches('#');
                                if let Ok(code) = normalize_room_code(bare) {
                                    let fallback_addr = if settings.auth_server_url.trim().is_empty()
                                    {
                                        settings.relay_address.trim().to_string()
                                    } else {
                                        String::new()
                                    };
                                    action = PrivateServerAction::JoinRoom {
                                        relay_addr: fallback_addr,
                                        code,
                                        room_password: state.join_room_password.clone(),
                                    };
                                } else {
                                    state.local_error = Some(e.to_string());
                                }
                            }
                        }
                    } else {
                        let manual_addr = state.manual_relay_addr.trim();
                        let auth_configured = !settings.auth_server_url.trim().is_empty();
                        match normalize_room_code(&state.manual_room_code) {
                            Ok(code) if !manual_addr.is_empty() => {
                                let relay_addr =
                                    if cfg!(target_arch = "wasm32") || manual_addr.contains(':') {
                                        manual_addr.to_string()
                                    } else {
                                        format!("{manual_addr}:30000")
                                    };
                                action = PrivateServerAction::JoinRoom {
                                    relay_addr,
                                    code,
                                    room_password: state.join_room_password.clone(),
                                };
                            }
                            Ok(code) if auth_configured => {
                                action = PrivateServerAction::JoinRoom {
                                    relay_addr: String::new(),
                                    code,
                                    room_password: state.join_room_password.clone(),
                                };
                            }
                            Ok(code) if !settings.relay_address.trim().is_empty() => {
                                let raw_addr = settings.relay_address.trim();
                                let relay_addr =
                                    if cfg!(target_arch = "wasm32") || raw_addr.contains(':') {
                                        raw_addr.to_string()
                                    } else {
                                        format!("{raw_addr}:30000")
                                    };
                                action = PrivateServerAction::JoinRoom {
                                    relay_addr,
                                    code,
                                    room_password: state.join_room_password.clone(),
                                };
                            }
                            Ok(_) => {
                                state.local_error = Some(
                                    "Enter a relay address, auth URL, or paste a combined invite code"
                                        .into(),
                                );
                            }
                            Err(e) => {
                                state.local_error = Some(e.to_string());
                            }
                        }
                    }
                }
            }
        }

        if let Some(ref msg) = state.copied_notice {
            ui.add_space(6.0);
            ui.label(
                RichText::new(msg)
                    .size(12.5)
                    .color(Color32::from_rgb(130, 255, 145)),
            );
        }
        if let Some(ref err) = state.local_error {
            ui.add_space(6.0);
            ui.label(
                RichText::new(err)
                    .size(12.5)
                    .color(Color32::from_rgb(255, 115, 115)),
            );
        } else if let Some(ref err) = relay_info.error_msg {
            ui.add_space(6.0);
            ui.label(
                RichText::new(err)
                    .size(12.5)
                    .color(Color32::from_rgb(255, 115, 115)),
            );
        } else if !relay_info.status_msg.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new(&relay_info.status_msg)
                    .size(12.5)
                    .color(Color32::from_rgb(180, 225, 255)),
            );
        }
    });

    action
}

fn ui_state_secret_visible(show: bool) -> bool {
    show
}
