mod controls;
mod curve;
mod design;
#[cfg(windows)]
mod diagnostics;
mod tools;
mod wake;
use design::action;

use crate::capture::Session;
#[cfg(windows)]
use crate::capture::{Pick, Picker};
use crate::{
    management::{field, Management},
    platform::Controller,
};
use eframe::egui::{self, Color32, RichText, TextureHandle, TextureOptions, Ui};
use horizon::{
    permissions::{Gate, State},
    protocol::Message,
    session::{Config, Event, Link},
    transport::Route,
    video::{Pixels, Profile},
    NAME,
};
use std::time::{Duration, Instant};

#[derive(PartialEq, Eq, Clone, Copy)]
enum Page {
    Home,
    Host,
    Viewer,
    Settings,
    Company,
    About,
}
pub struct Desktop {
    page: Page,
    #[cfg(windows)]
    picker: Option<Picker>,
    #[cfg(not(windows))]
    sources: crate::capture::Sources,
    capture: Option<Session>,
    latest: Option<Pixels>,
    preview: Option<TextureHandle>,
    link: Option<Link>,
    gate: Gate,
    controller: Controller,
    company: Management,
    tools: tools::Tools,
    wake: wake::Wake,
    profile: Profile,
    address: String,
    relay: bool,
    vnc: bool,
    relay_certificate: String,
    strict: bool,
    dark: bool,
    invitation: String,
    peer: String,
    security: String,
    error: String,
    control_allowed: bool,
    viewer_epoch: u64,
    fullscreen: bool,
    frames: u32,
    fps: f32,
    measured: Instant,
    rate: f32,
    previous_bytes: u64,
    history: Vec<String>,
    since: Instant,
    show_details: bool,
}
impl Default for Desktop {
    fn default() -> Self {
        Self {
            page: Page::Home,
            #[cfg(windows)]
            picker: None,
            #[cfg(not(windows))]
            sources: Default::default(),
            capture: None,
            latest: None,
            preview: None,
            link: None,
            gate: Gate::default(),
            controller: Controller::default(),
            company: Management::default(),
            tools: Default::default(),
            wake: Default::default(),
            profile: Profile::BALANCED,
            address: "127.0.0.1:7420".into(),
            relay: false,
            vnc: false,
            relay_certificate: String::new(),
            strict: false,
            dark: true,
            invitation: String::new(),
            peer: String::new(),
            security: String::new(),
            error: String::new(),
            control_allowed: false,
            viewer_epoch: 0,
            fullscreen: false,
            frames: 0,
            fps: 0.0,
            measured: Instant::now(),
            rate: 0.0,
            previous_bytes: 0,
            history: Vec::new(),
            since: Instant::now(),
            show_details: false,
        }
    }
}
impl Desktop {
    fn capturing(&self) -> bool {
        self.capture.is_some()
    }
    fn picking(&self) -> bool {
        #[cfg(windows)]
        {
            self.picker.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
    fn end(&mut self, ctx: &egui::Context, error: Option<String>) {
        self.controller.clear();
        self.controller = Controller::default();
        if self.link.take().is_some() {
            self.history.insert(
                0,
                format!(
                    "{}  ·  {} s  ·  {}",
                    if self.page == Page::Host {
                        "Host"
                    } else {
                        "Viewer"
                    },
                    self.since.elapsed().as_secs(),
                    self.peer
                ),
            );
            self.history.truncate(50);
        }
        if self.fullscreen {
            self.toggle_fullscreen(ctx);
        }
        self.tools = Default::default();
        self.capture = None;
        self.latest = None;
        #[cfg(windows)]
        {
            self.picker = None;
        }
        self.gate = Gate::default();
        self.gate.state = if error.is_some() {
            State::Error
        } else {
            State::Disconnected
        };
        self.preview = None;
        self.invitation.clear();
        self.peer.clear();
        self.security.clear();
        self.viewer_epoch = 0;
        self.error = error.unwrap_or_default();
        self.control_allowed = false;
        self.previous_bytes = 0;
        self.frames = 0;
        self.fps = 0.0;
        self.rate = 0.0;
        self.show_details = false;
        self.vnc = false;
        ctx.request_repaint();
    }
    fn start(&mut self) {
        self.error.clear();
        let config = Config {
            input_available: self.controller.available(),
            route: Route {
                address: self.address.trim().to_owned(),
                relay_cert: if self.relay {
                    self.relay_certificate.trim().to_string()
                } else {
                    String::new()
                },
            },
            strict: self.strict,
            company: self.company.enabled.then(|| self.company.api.clone()),
            device: self.company.device,
        };
        if self.relay && config.route.relay_cert.is_empty() {
            self.error = "Paste the relay server certificate first.".into();
            return;
        }
        self.link = Some(if self.vnc && self.page == Page::Host {
            Link::vnc_host(config)
        } else {
            Link::start(
                config,
                (self.page == Page::Viewer).then(|| std::mem::take(&mut self.invitation)),
            )
        });
        self.gate.state = State::Connecting;
        self.since = Instant::now();
        self.measured = self.since;
    }
    fn send(&mut self, ctx: &egui::Context, msg: Message) {
        if self
            .link
            .as_ref()
            .is_some_and(|l| l.commands.try_send(msg).is_err())
        {
            self.end(ctx, Some("Connection stalled. Please pair again.".into()));
        }
    }
    fn texture(&mut self, ctx: &egui::Context, image: egui::ColorImage) {
        if let Some(texture) = &mut self.preview {
            texture.set(image, TextureOptions::LINEAR);
        } else {
            self.preview = Some(ctx.load_texture("preview", image, TextureOptions::LINEAR));
        }
        self.frames += 1;
    }
    fn update_capture(&mut self, ctx: &egui::Context) -> Result<(), String> {
        #[cfg(windows)]
        {
            if let Some(picker) = &self.picker {
                match picker.poll()? {
                    Pick::Pending => return Ok(()),
                    Pick::Cancelled => {
                        self.picker = None;
                        return Ok(());
                    }
                    Pick::Selected(source) => {
                        self.picker = None;
                        self.capture = Some(source);
                    }
                }
            }
        }
        if let Some(source) = &self.capture {
            #[cfg(windows)]
            source.set_fps(self.profile.fps);
            if let Some(image) = source.take_latest()? {
                let [w, h] = image.size;
                let pixels = Pixels::scale(w, h, self.profile, |i| {
                    let p = image.pixels[i];
                    [p.r(), p.g(), p.b()]
                });
                if self.gate.streaming() {
                    if let Some(link) = &self.link {
                        link.source.send_replace(Some((pixels, self.profile)));
                    }
                } else {
                    self.latest = Some(pixels);
                }
                self.texture(ctx, image);
            }
        }
        if self.page == Page::Viewer && self.gate.streaming() {
            if let Some(link) = &mut self.link {
                if link.remote.has_changed().unwrap_or(false) {
                    let latest = link.remote.borrow_and_update().clone();
                    if let Some(p) = latest {
                        self.texture(
                            ctx,
                            egui::ColorImage::from_rgb(
                                [p.width as usize, p.height as usize],
                                &p.rgb,
                            ),
                        );
                    }
                }
            }
        }
        Ok(())
    }
    fn events(&mut self, ctx: &egui::Context) {
        if self.page == Page::Host
            && self.link.is_some()
            && (self.controller.emergency() || ctx.input(|i| i.viewport().minimized == Some(true)))
        {
            self.end(ctx, None);
            return;
        }
        for _ in 0..64 {
            let Some(link) = &mut self.link else { break };
            if link.closed() {
                self.controller.clear();
            }
            let event = match link.events.try_recv() {
                Ok(e) => e,
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                Err(_) => {
                    self.end(ctx, Some("Connection closed unexpectedly.".into()));
                    break;
                }
            };
            match event {
                Event::Invitation(code) => self.invitation = code,
                Event::VncInvitation {
                    secret,
                    address,
                    fingerprint,
                    ..
                } => {
                    self.invitation = secret;
                    self.address = address;
                    self.security=format!("Verify certificate SHA-256 before pasting the one-time password • {fingerprint}");
                }
                Event::Peer {
                    fingerprint,
                    local,
                    security,
                    technician,
                    sharing,
                    control,
                } => {
                    self.tools.sharing = sharing;
                    self.security = format!("This device  {local}\n{security}");
                    self.peer = match technician {
                        Some(name) => format!("Verified technician {name}  ·  {fingerprint}"),
                        None if self.vnc => format!("VNC viewer at {fingerprint} • view only"),
                        None => format!("Peer key  {fingerprint}"),
                    };
                    self.control_allowed = control && self.controller.available();
                    self.invitation.clear();
                    self.gate = Gate::pending();
                }
                Event::Closed(reason) => {
                    self.end(ctx, (reason != "Disconnected").then_some(reason));
                    break;
                }
                Event::Control(message) => match message {
                    Message::Tool(tool) => self.incoming_tool(ctx, tool),
                    Message::Display {
                        control, sharing, ..
                    } => {
                        self.control_allowed = control;
                        self.tools.sharing = sharing;
                    }
                    Message::View => {
                        self.gate.state = State::ViewOnly;
                        self.viewer_epoch = 0;
                    }
                    Message::Grant { epoch } => {
                        self.tools.reset();
                        self.gate.state = State::ControlApproved;
                        self.viewer_epoch = epoch;
                        self.gate.requested = false;
                    }
                    Message::Pause => {
                        self.tools.reset();
                        self.gate.state = State::Paused;
                        self.viewer_epoch = 0;
                        self.preview = None;
                        self.gate.requested = false;
                    }
                    Message::Revoke => {
                        self.gate.state = State::ViewOnly;
                        self.viewer_epoch = 0;
                        self.gate.requested = false;
                    }
                    Message::AskControl => {
                        if self.control_allowed {
                            let _ = self.gate.request();
                        } else {
                            self.send(ctx, Message::Revoke);
                        }
                    }
                    Message::Input { epoch, event }
                        if self.gate.permits(epoch, &event) && !link.closed() =>
                    {
                        if let Err(reason) = self.controller.apply(event) {
                            self.end(ctx, Some(reason));
                            break;
                        }
                    }
                    _ => {}
                },
            }
        }
        if self.measured.elapsed() >= Duration::from_secs(1) {
            let seconds = self.measured.elapsed().as_secs_f32();
            self.fps = self.frames as f32 / seconds;
            self.frames = 0;
            let bytes = self.link.as_ref().map_or(0, |l| l.stats.borrow().bytes);
            self.rate = bytes.saturating_sub(self.previous_bytes) as f32 * 8.0 / seconds / 1e6;
            self.previous_bytes = bytes;
            self.measured = Instant::now();
        }
    }

    fn connection_fields(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.selectable_label(!self.relay, "Direct LAN").clicked() && self.relay {
                self.address = "127.0.0.1:7420".into();
                self.relay = false;
            }
            if ui.selectable_label(self.relay, "Relay").clicked() && !self.relay {
                self.address = "127.0.0.1:7444".into();
                self.relay = true;
            }
        });
        field(
            ui,
            if self.relay {
                "Relay address"
            } else if self.page == Page::Host {
                "Listen address"
            } else {
                "Host address"
            },
            &mut self.address,
            false,
        );
        if self.relay {
            field(ui, "Server certificate", &mut self.relay_certificate, false);
        }
        if self.company.enabled || self.relay || self.page != Page::Host {
            self.vnc = false;
        } else {
            ui.checkbox(&mut self.vnc, "VNC viewer compatibility • LAN, view only");
            if self.vnc {
                ui.label("Use a private IPv4 address. Requires RFB 3.8, VeNCrypt X509Plain and TLS 1.3. Keep the session short. Raw video uses more bandwidth.");
            }
        }
        if self.company.enabled {
            ui.strong(format!(
                "Company authorization  ·  {}",
                self.company.api.address
            ));
        }
        ui.checkbox(&mut self.strict, "Require hybrid post-quantum key exchange");
    }
    fn page(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        match self.page {
            Page::Home => self.home(ui),
            Page::Host => {
                ui.heading("Get help");
                self.connection_fields(ui);
                ui.add_space(14.0);
                #[cfg(not(windows))]
                match self.sources.select(ui, self.profile.fps) {
                    Ok(Some(source)) => {
                        self.error.clear();
                        self.capture = Some(source);
                    }
                    Ok(None) => {}
                    Err(e) => self.error = e,
                }
                #[cfg(windows)]
                {
                    ui.label("Start a local preview. You approve each request before sharing.");
                    if self.picking() {
                        ui.spinner();
                        ui.label("Waiting for Windows selection…");
                        return;
                    }
                    if action(ui, "Select screen") {
                        self.error.clear();
                        match Picker::open(_frame) {
                            Ok(p) => self.picker = Some(p),
                            Err(e) => self.error = e,
                        }
                    }
                    ui.label(
                        "The Windows picker supports view-only sharing of a window or display.",
                    );
                    ui.add_space(12.0);
                    ui.strong("Displays available for optional control");
                    ui.label("Control requires a second approval. Keep this window open. Minimizing it ends the session.");
                    for (index, m) in crate::platform::monitors().into_iter().enumerate() {
                        let r = m.rect;
                        if ui
                            .button(format!(
                                "Preview monitor {}   ·   {} × {}   ·   origin ({}, {})",
                                index + 1,
                                r.right - r.left,
                                r.bottom - r.top,
                                r.left,
                                r.top
                            ))
                            .clicked()
                        {
                            self.error.clear();
                            match m.start() {
                                Ok(s) => {
                                    self.capture = Some(s);
                                    self.controller.monitor = Some(m);
                                }
                                Err(e) => self.error = e,
                            }
                        }
                    }
                }
            }
            Page::Viewer => {
                ui.heading("Provide support");
                self.connection_fields(ui);
                field(ui, "One-time invitation", &mut self.invitation, true);
                if action(ui, "Request access") {
                    self.start();
                }
            }
            Page::Settings => {
                ui.heading("Settings");
                ui.checkbox(&mut self.dark, "Dark theme");
                ui.separator();
                self.wake.ui(ui);
                ui.separator();
                ui.heading("Screen quality");
                ui.horizontal_wrapped(|ui| {
                    for (label, p) in [
                        ("Low bandwidth", Profile::LOW),
                        ("Balanced", Profile::BALANCED),
                        ("High quality", Profile::HIGH),
                    ] {
                        if ui.selectable_label(self.profile == p, label).clicked() {
                            self.profile = p;
                        }
                    }
                });
                ui.label("Custom settings");
                ui.add(
                    egui::Slider::new(&mut self.profile.height, 180..=1080).text("Maximum height"),
                );
                ui.add(egui::Slider::new(&mut self.profile.quality, 10..=95).text("JPEG quality"));
                ui.add(egui::Slider::new(&mut self.profile.fps, 1..=30).text("FPS limit"));
                ui.checkbox(&mut self.profile.regions, "Send changed regions");
                ui.separator();
                ui.heading("Security");
                ui.checkbox(&mut self.strict, "Require hybrid post-quantum key exchange");
                ui.label("Automatic mode negotiates TLS 1.3 and prefers hybrid exchange. Compare peer fingerprints over a trusted channel.");
            }
            Page::Company => self.company.ui(ui),
            Page::About => {
                ui.heading(RichText::new(NAME).size(32.));
                ui.label(concat!(
                    "University edition  ·  ",
                    env!("CARGO_PKG_VERSION")
                ));
                ui.label("Attended sessions use one-time invitations and end-to-end TLS 1.3.");
                ui.add_space(5.);
                design::developer_credit(ui);
                ui.add_space(10.);
                ui.heading(RichText::new("Session history").size(21.));
                if self.history.is_empty() {
                    ui.label("No connections during this run.");
                }
                for entry in &self.history {
                    ui.label(entry);
                }
            }
        }
    }
    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }
    fn active(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let host = self.page == Page::Host;
        let mut stopped = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(if host { "Stop sharing" } else { "Disconnect" })
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(Color32::from_rgb(181, 46, 62))
                    .min_size(egui::vec2(116.0, 32.0)),
                )
                .clicked()
            {
                stopped = true
            }
            let status = match self.gate.state {
                _ if self.link.is_none() => "Local preview",
                State::Connecting => "Connecting",
                State::PendingApproval if host => "Incoming request",
                State::PendingApproval => "Waiting for approval",
                State::ViewOnly => "Sharing  ·  View only",
                State::ControlApproved => "Sharing  ·  Control approved",
                State::Paused => "Sharing paused",
                _ => "Idle",
            };
            ui.strong(status);
            #[cfg(windows)]
            if host && self.link.is_some() {
                ui.label("Hold F12 to stop");
            }
            if !host
                && ui
                    .button(if self.fullscreen {
                        "Exit fullscreen"
                    } else {
                        "Fullscreen"
                    })
                    .clicked()
            {
                self.toggle_fullscreen(ctx);
            }
            if self.link.is_some() && !self.peer.is_empty() {
                ui.toggle_value(&mut self.show_details, "Connection details");
            }
        });
        if stopped {
            self.end(ctx, None);
            return;
        }
        if self.link.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label(&self.address);
                if self.preview.is_none() {
                    ui.label("Waiting for the first frame…");
                } else if action(ui, "Create invitation") {
                    self.start();
                }
            });
        } else if !self.invitation.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if action(
                    ui,
                    if self.vnc {
                        "Copy VNC password"
                    } else {
                        "Copy invitation"
                    },
                ) {
                    ctx.copy_text(self.invitation.clone())
                }
                ui.label(format!("{}  ·  Single use, 5 minutes", self.address));
            });
            if self.vnc {
                ui.strong("VNC username: horizon • use the invitation password only");
                ui.label(&self.security);
            }
        }
        if self.show_details || self.gate.state == State::PendingApproval {
            ui.label(&self.peer);
            ui.label(&self.security);
        }
        if host {
            if self.gate.state == State::PendingApproval {
                ui.horizontal_wrapped(|ui| {
                    if action(ui, "Allow viewing") {
                        self.approve(ctx);
                    }
                    if ui.button("Decline").clicked() {
                        self.end(ctx, None);
                    }
                });
            } else if self.gate.streaming() && !self.vnc {
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Pause").clicked() {
                        self.restrict(ctx, true);
                        return;
                    }
                    if self.gate.requested {
                        ui.strong("Allow mouse and keyboard access to this desktop?");
                        if action(ui, "Allow control") {
                            self.tools.reset();
                            let m = self.gate.grant().unwrap();
                            self.send(ctx, m);
                        }
                        if ui.button("Deny").clicked() {
                            self.restrict(ctx, false);
                        }
                    } else if self.gate.state == State::ControlApproved
                        && ui.button("Revoke control").clicked()
                    {
                        self.restrict(ctx, false);
                    }
                });
            } else if self.gate.state == State::Paused && ui.button("Resume view only").clicked() {
                self.approve(ctx);
            }
        } else if self.gate.state == State::ViewOnly {
            if !self.control_allowed {
                ui.label("This session is view only.");
            } else if self.gate.requested {
                ui.label("Waiting for control approval…");
            } else if ui.button("Request control").clicked() {
                self.gate.requested = true;
                self.send(ctx, Message::AskControl);
            }
        }
        if self.gate.state == State::ViewOnly && !self.vnc {
            self.tool_panel(ui, ctx);
        }
        ui.horizontal_wrapped(|ui| {
            if let Some(capture) = &self.capture {
                ui.label(format!(
                    "{}  ·  {:.1} ms readback",
                    capture.name(),
                    capture.processing_ms()
                ));
            }
            if let Some(tex) = &self.preview {
                let [w, h] = tex.size();
                ui.label(format!("{w} × {h}  ·  {:.1} FPS", self.fps));
            }
            if let Some(link) = &self.link {
                let stats = link.stats.borrow();
                if self.vnc {
                    ui.label(format!("VNC • {:.2} Mbps • #{}", self.rate, stats.sequence));
                } else {
                    ui.label(format!(
                        "{:.2} Mbps  ·  {} ms RTT  ·  {:.1} ms JPEG  ·  #{}",
                        self.rate,
                        stats.rtt_ms,
                        stats.encode_us as f32 / 1000.0,
                        stats.sequence
                    ));
                }
            }
        });
        let (rect, _) = ui.allocate_exact_size(
            ui.available_size().max(egui::Vec2::ZERO),
            egui::Sense::hover(),
        );
        ui.painter()
            .rect_filled(rect, 6.0, Color32::from_rgb(5, 13, 25));
        if let Some(texture) = &self.preview {
            let size = texture.size_vec2();
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            let fitted = egui::Rect::from_center_size(rect.center(), size * scale);
            let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
            ui.painter().image(texture.id(), fitted, uv, Color32::WHITE);
            if !host && self.gate.state == State::ControlApproved {
                self.forward(ctx, fitted);
            }
        }
    }
    fn approve(&mut self, ctx: &egui::Context) {
        if let Ok(msg) = self.gate.view() {
            self.send(ctx, msg);
            if let (Some(pixels), Some(link)) = (self.latest.take(), self.link.as_ref()) {
                link.source.send_replace(Some((pixels, self.profile)));
            }
        }
    }
    fn restrict(&mut self, ctx: &egui::Context, pause: bool) {
        self.controller.clear();
        if let Some(link) = &self.link {
            if pause {
                self.tools.reset();
                self.latest = link.source.send_replace(None).map(|(p, _)| p);
            }
        }
        if let Ok(msg) = self.gate.revoke(pause) {
            self.send(ctx, msg);
        }
    }
}

impl eframe::App for Desktop {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        ctx.set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        if self.fullscreen && ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.toggle_fullscreen(ctx);
        }
        self.events(ctx);
        if let Err(e) = self.update_capture(ctx) {
            self.end(ctx, Some(e));
        }
        let active = self.capturing() || self.link.is_some();
        let bg = if self.dark {
            Color32::from_rgb(13, 23, 35)
        } else {
            Color32::from_rgb(239, 244, 247)
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(bg)
                    .inner_margin(if active { 12 } else { 26 }),
            )
            .show(ctx, |ui| {
                design::style(ui);
                if active {
                    self.active(ui, ctx);
                    return;
                }
                self.navigation(ui);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(12.0);
                    if !self.error.is_empty() {
                        ui.colored_label(ui.visuals().error_fg_color, &self.error);
                    } else if self.gate.state == State::Disconnected
                        && matches!(self.page, Page::Host | Page::Viewer)
                    {
                        ui.label("Session ended. Use a fresh invitation to connect again.");
                    }
                    self.page(ui, frame);
                });
            });
        if active || self.picking() || self.link.is_some() || self.capturing() {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }
}
