use super::{egui, Desktop, Message, Page, State, Ui};
use horizon::tools::{Incoming, Outgoing, Tool, MAX_FILE};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub(super) struct Tools {
    pub sharing: bool,
    open: bool,
    unread: bool,
    messages: VecDeque<(bool, bool, String)>,
    draft: String,
    status: String,
    file: Option<PathBuf>,
    incoming: Option<Incoming>,
    outgoing: Option<Outgoing>,
    shot_pending: bool,
    shot_allowed: bool,
}

fn save_in(dir: &Path, bytes: &[u8], photo: bool) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let suffix = if photo { "jpg" } else { "download" };
    let path = dir.join(format!(
        "Horizon-{}.{}",
        horizon::video::milliseconds(),
        suffix
    ));
    let mut file = File::create_new(&path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(path)
}
fn save(bytes: &[u8], photo: bool) -> io::Result<PathBuf> {
    let home =
        std::env::home_dir().ok_or_else(|| io::Error::other("Home directory unavailable"))?;
    save_in(&home.join("Downloads").join("Horizon"), bytes, photo)
}
fn selected_file(path: &Path) -> io::Result<(String, Vec<u8>)> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE as u64 {
        return Err(io::Error::other("Drop one regular file of 1 byte to 4 MiB"));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE as u64 + 1)
        .read_to_end(&mut bytes)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("Missing file name"))?;
    Ok((name.to_string_lossy().into_owned(), bytes))
}

impl Tools {
    pub fn reset(&mut self) {
        *self = Self {
            sharing: self.sharing,
            ..Self::default()
        };
    }
    fn message(&mut self, mine: bool, clip: bool, text: String) {
        if self.messages.len() >= 50 {
            self.messages.pop_front();
        }
        self.messages.push_back((mine, clip, text));
    }
    fn receive(&mut self, msg: Tool) -> Option<Tool> {
        match msg {
            Tool::Chat(text) => self.message(false, false, text),
            Tool::Clipboard(text) => self.message(false, true, text),
            Tool::SnapshotRequest => self.shot_pending = true,
            Tool::SnapshotDecision(allow) if self.shot_pending => {
                self.shot_pending = false;
                self.shot_allowed = allow;
                self.status = if allow {
                    "One snapshot approved"
                } else {
                    "Snapshot declined"
                }
                .into();
            }
            Tool::Offer { id, name, size } => {
                if self.incoming.is_some() {
                    return Some(Tool::Decline(id));
                }
                self.incoming = Incoming::new(id, name, size).ok();
            }
            Tool::Pull { id, offset } => {
                let tx = self.outgoing.as_mut().filter(|s| s.id == id)?;
                match tx.pull(id, offset) {
                    Ok(Some(data)) => return Some(data),
                    Ok(None) => self.status = "File received by peer".into(),
                    Err(_) => {
                        self.outgoing = None;
                        self.status = "Transfer stopped • invalid acknowledgement".into();
                        return Some(Tool::Cancel(id));
                    }
                }
                self.outgoing = None;
            }
            Tool::Data {
                id,
                offset,
                content,
            } => {
                let rx = self.incoming.as_mut().filter(|s| s.id == id)?;
                match rx.data(id, offset, &content) {
                    Ok(pull) => {
                        if rx.complete().is_some() {
                            self.unread = true;
                        }
                        return Some(pull);
                    }
                    Err(_) => {
                        self.incoming = None;
                        self.status = "Invalid transfer discarded".into();
                        return Some(Tool::Decline(id));
                    }
                }
            }
            Tool::Decline(id) if self.outgoing.as_ref().is_some_and(|s| s.id == id) => {
                self.outgoing = None;
                self.status = "File declined or cancelled".into();
            }
            Tool::Cancel(id) if self.incoming.as_ref().is_some_and(|s| s.id == id) => {
                self.incoming = None;
                self.status = "Sender cancelled".into();
            }
            _ => return None,
        }
        self.unread = true;
        None
    }
    fn offer(&mut self, path: &Path) -> Option<Tool> {
        let result = selected_file(path)
            .map_err(|e| e.to_string())
            .and_then(|(name, bytes)| {
                Outgoing::offer(horizon::video::milliseconds(), name, bytes)
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok((tx, offer)) => {
                self.outgoing = Some(tx);
                self.file = None;
                self.status.clear();
                Some(offer)
            }
            Err(e) => {
                self.status = e;
                None
            }
        }
    }
    fn files(&mut self, ui: &mut Ui) -> Option<Tool> {
        let mut send = None;
        if let Some(rx) = &mut self.incoming {
            ui.strong(format!("Incoming • {} ({} bytes)", rx.name, rx.size));
            let id = rx.id;
            let mut clear = false;
            ui.horizontal_wrapped(|ui| {
                if let Some(bytes) = rx.complete() {
                    if ui.button("Save as .download").clicked() {
                        match save(bytes, false) {
                            Ok(path) => {
                                self.status = format!("Saved {} as {}", rx.name, path.display());
                                clear = true;
                            }
                            Err(e) => self.status = e.to_string(),
                        }
                    }
                } else if let Some(n) = rx.progress() {
                    ui.label(format!("Received {n} bytes"));
                } else if ui.button("Accept into memory").clicked() {
                    send = rx.accept().ok();
                }
                if ui.button("Discard").clicked() {
                    clear = true;
                    send = Some(Tool::Decline(id));
                }
            });
            if clear {
                self.incoming = None;
            }
        }
        if let Some(tx) = &self.outgoing {
            let id = tx.id;
            ui.label(if tx.sent == 0 {
                "Waiting for acceptance".into()
            } else {
                format!("Sent {} bytes", tx.sent)
            });
            if ui.button("Cancel transfer").clicked() {
                self.outgoing = None;
                send = Some(Tool::Cancel(id));
            }
        } else {
            if let Some(path) =
                ui.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                self.file = Some(path);
            }
            if let Some(path) = self.file.clone() {
                ui.label(path.display().to_string());
                if ui.button("Offer file").clicked() {
                    send = self.offer(&path);
                }
                if ui.button("Remove selection").clicked() {
                    self.file = None;
                }
            } else {
                ui.label("Drop a file here to select it • 4 MiB max");
            }
        }
        send
    }
}

impl Desktop {
    pub(super) fn incoming_tool(&mut self, ctx: &egui::Context, msg: Tool) {
        if self.gate.state == State::ViewOnly
            && msg.permitted(self.page == Page::Viewer, self.tools.sharing)
        {
            if let Some(reply) = self.tools.receive(msg) {
                self.send(ctx, Message::Tool(reply));
            }
        }
    }
    pub(super) fn tool_panel(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let host = self.page == Page::Host;
        let t = &mut self.tools;
        let mut send = None;
        let mut snapshot = false;
        ui.horizontal_wrapped(|ui| {
            ui.toggle_value(
                &mut t.open,
                if t.unread {
                    "Session tools • New"
                } else {
                    "Session tools"
                },
            );
            if t.sharing {
                if host && t.shot_pending {
                    ui.strong("Allow one screenshot?");
                    for (label, allow) in [("Allow once", true), ("Decline", false)] {
                        if ui.button(label).clicked() {
                            t.shot_pending = false;
                            send = Some(Tool::SnapshotDecision(allow));
                        }
                    }
                } else if host || t.shot_allowed {
                    if ui.button("Save screenshot").clicked() {
                        snapshot = true;
                    }
                } else if !t.shot_pending && ui.button("Request screenshot").clicked() {
                    t.shot_pending = true;
                    send = Some(Tool::SnapshotRequest);
                } else if t.shot_pending {
                    ui.label("Waiting for approval");
                }
            }
        });
        if snapshot {
            let result = self.link.as_ref().and_then(|l| {
                if host {
                    l.source.borrow().as_ref().map(|(p, _)| p.snapshot())
                } else {
                    l.remote.borrow().as_ref().map(|p| p.snapshot())
                }
            });
            match result {
                Some(Ok(bytes)) => match save(&bytes, true) {
                    Ok(path) => {
                        t.shot_allowed = false;
                        t.status = format!("Saved {}", path.display());
                    }
                    Err(e) => t.status = e.to_string(),
                },
                _ => t.status = "No frame available".into(),
            }
            t.open = true;
        }
        if t.open {
            t.unread = false;
            let height = (ui.available_height() * 0.56).clamp(96., 240.);
            ui.columns(2, |panes| {
                let left = &mut panes[0];
                egui::ScrollArea::vertical()
                    .id_salt("chat")
                    .stick_to_bottom(true)
                    .max_height(height - 91.)
                    .show(left, |ui| {
                        if t.messages.is_empty() {
                            ui.weak("Chat • paste only text you intend to share");
                        }
                        for (mine, clip, text) in &t.messages {
                            ui.strong(match (mine, clip) {
                                (true, _) => "You",
                                (false, true) => "Peer • shared text",
                                _ => "Peer",
                            });
                            ui.label(text);
                            if *clip && !mine && ui.small_button("Copy to clipboard").clicked() {
                                ctx.copy_text(text.clone());
                            }
                        }
                    });
                #[cfg(windows)]
                if host
                    && t.sharing
                    && t.draft.is_empty()
                    && left.small_button("Draft local Windows report").clicked()
                {
                    t.draft = super::diagnostics::report();
                }
                left.add(
                    egui::TextEdit::multiline(&mut t.draft)
                        .desired_rows(2)
                        .desired_width(f32::INFINITY)
                        .char_limit(1800),
                );
                left.horizontal_wrapped(|ui| {
                    let chat = ui.button("Send chat").clicked();
                    let clip = t.sharing && ui.button("Share text").clicked();
                    if chat || clip {
                        let tool = if clip {
                            Tool::Clipboard(t.draft.clone())
                        } else {
                            Tool::Chat(t.draft.clone())
                        };
                        match tool.validate() {
                            Ok(()) => {
                                let text = std::mem::take(&mut t.draft);
                                t.message(true, clip, text);
                                send = Some(tool);
                            }
                            Err(e) => t.status = e.to_string(),
                        }
                    }
                });
                egui::ScrollArea::vertical()
                    .id_salt("files")
                    .max_height(height)
                    .show(&mut panes[1], |ui| {
                        if t.sharing {
                            if let Some(msg) = t.files(ui) {
                                send = Some(msg);
                            }
                        } else {
                            ui.weak("File and text sharing unavailable");
                        }
                        if !t.status.is_empty() {
                            ui.label(&t.status);
                        }
                    });
            });
            ui.separator();
        }
        if let Some(tool) = send {
            self.send(ctx, Message::Tool(tool));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn privacy_and_reset() {
        let mut t = Tools {
            sharing: true,
            ..Default::default()
        };
        t.receive(Tool::SnapshotDecision(true));
        assert!(!t.shot_allowed);
        t.shot_pending = true;
        t.receive(Tool::SnapshotDecision(true));
        assert!(t.shot_allowed);
        for n in 0..52 {
            t.receive(Tool::Chat(n.to_string()));
        }
        assert_eq!(t.messages.len(), 50);
        assert_eq!(t.messages[0].2, "2");
        t.receive(Tool::Offer {
            id: 10,
            name: "example".into(),
            size: 2,
        });
        assert!(matches!(
            t.receive(Tool::Offer {
                id: 11,
                name: "second".into(),
                size: 2
            }),
            Some(Tool::Decline(11))
        ));
        assert!(matches!(
            t.receive(Tool::Data {
                id: 10,
                offset: 0,
                content: "YWI=".into()
            }),
            Some(Tool::Decline(10))
        ));
        assert!(t.incoming.is_none());
        t.reset();
        assert!(t.sharing && t.messages.is_empty() && !t.shot_allowed);
    }
    #[test]
    fn local_save_and_explicit_selection() -> io::Result<()> {
        let dir = std::env::temp_dir().join(horizon::security::token().unwrap());
        let path = save_in(&dir, b"abc", false)?;
        assert_eq!(path.extension().unwrap(), "download");
        let (name, bytes) = selected_file(&path)?;
        assert_eq!(bytes, b"abc");
        assert!(!name.contains(std::path::MAIN_SEPARATOR));
        assert!(selected_file(&dir).is_err());
        fs::remove_file(path)?;
        fs::remove_dir(dir)
    }
    #[test]
    fn render_small_session_panel() {
        let ctx = egui::Context::default();
        let mut app = Desktop::default();
        app.tools.open = true;
        app.tools.sharing = true;
        app.tools.receive(Tool::Chat("Welcome".into()));
        app.tools.receive(Tool::Offer {
            id: 1,
            name: "report.pdf".into(),
            size: 123,
        });
        app.gate.state = State::ViewOnly;
        for page in [Page::Host, Page::Viewer] {
            app.page = page;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(540., 410.),
                )),
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.tool_panel(ui, ctx);
                    assert!(ui.available_height() > 60.);
                });
            });
            assert!(!out.shapes.is_empty());
        }
    }
}
