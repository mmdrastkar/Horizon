use eframe::egui::{self, Ui};
use horizon::api::Service;
use serde_json::{json, Value};
use tokio::sync::oneshot;

pub struct Management {
    pub api: Service,
    pub enabled: bool,
    pub device: i64,
    organization: String,
    name: String,
    role: String,
    group: i64,
    member: i64,
    hybrid: bool,
    control: bool,
    sharing: bool,
    action: String,
    pending: Option<oneshot::Receiver<Result<Value, String>>>,
    response: Value,
}
impl Default for Management {
    fn default() -> Self {
        Self {
            api: Service {
                address: "127.0.0.1:7443".into(),
                ..Default::default()
            },
            enabled: false,
            device: 1,
            organization: String::new(),
            name: String::new(),
            role: "technician".into(),
            group: 1,
            member: 1,
            hybrid: true,
            control: false,
            sharing: false,
            action: "devices".into(),
            pending: None,
            response: Value::Null,
        }
    }
}
pub fn field(ui: &mut Ui, label: &str, text: &mut String, hidden: bool) {
    ui.label(label);
    ui.add(
        egui::TextEdit::singleline(text)
            .password(hidden)
            .desired_width(460.0)
            .char_limit(8192),
    );
}
impl Management {
    pub fn ui(&mut self, ui: &mut Ui) {
        ui.heading("Organization");
        field(ui, "HTTPS server", &mut self.api.address, false);
        field(ui, "Server certificate", &mut self.api.certificate, false);
        field(
            ui,
            "Account key, device key or invitation",
            &mut self.api.credential,
            true,
        );
        if ui.button("Clear credentials and results").clicked() {
            self.api.credential.clear();
            self.enabled = false;
            self.pending = None;
            self.response = Value::Null;
        }
        ui.checkbox(
            &mut self.enabled,
            "Require company authorization for this connection",
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("Target device ID");
            ui.add(egui::DragValue::new(&mut self.device).range(1..=i64::MAX));
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            for action in [
                "health",
                "profile",
                "devices",
                "members",
                "groups",
                "assignments",
                "history",
                "audit",
                "policy",
            ] {
                if ui.selectable_label(self.action == action, action).clicked() {
                    self.action = action.into();
                    self.submit();
                }
            }
        });
        ui.collapsing("Manage accounts, devices and policy", |ui| {
            egui::ComboBox::from_label("Operation")
                .selected_text(&self.action)
                .show_ui(ui, |ui| {
                    for action in [
                        "change_role",
                        "move_device",
                        "register",
                        "member",
                        "group",
                        "invite",
                        "enroll",
                        "assign",
                        "unassign",
                        "remove",
                        "revoke",
                        "set_policy",
                    ] {
                        ui.selectable_value(&mut self.action, action.to_owned(), action);
                    }
                });
            let action = self.action.as_str();
            if action == "register" {
                field(ui, "Organization name", &mut self.organization, false);
            }
            if matches!(action, "register" | "member" | "group" | "enroll") {
                field(ui, "Name", &mut self.name, false);
            }
            if matches!(action, "change_role" | "move_device") {
                ui.label(
                    "This ends affected sessions. A role change also clears group assignments.",
                );
            }
            if matches!(action, "member" | "change_role") {
                egui::ComboBox::from_label("Role")
                    .selected_text(&self.role)
                    .show_ui(ui, |ui| {
                        for role in ["admin", "technician", "employee", "auditor"] {
                            ui.selectable_value(&mut self.role, role.into(), role);
                        }
                    });
            }
            if matches!(action, "assign" | "unassign" | "invite" | "move_device") {
                ui.horizontal(|ui| {
                    ui.label("Group ID");
                    ui.add(egui::DragValue::new(&mut self.group).range(1..=i64::MAX));
                });
            }
            if matches!(action, "assign" | "unassign" | "revoke" | "change_role") {
                ui.horizontal(|ui| {
                    ui.label("Member ID");
                    ui.add(egui::DragValue::new(&mut self.member).range(1..=i64::MAX));
                });
            }
            if action == "set_policy" {
                ui.checkbox(&mut self.hybrid, "Require hybrid key exchange");
                ui.checkbox(&mut self.control, "Permit local control approval");
                ui.checkbox(
                    &mut self.sharing,
                    "Permit files, clipboard text and snapshots",
                );
            }
            if ui
                .add_enabled(
                    self.pending.is_none(),
                    egui::Button::new(format!("Apply {}", self.action)),
                )
                .clicked()
            {
                self.submit();
            }
        });
        if let Some(rx) = &mut self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.response = result.unwrap_or_else(|e| json!({"error":e}));
                    self.pending = None;
                }
                Err(oneshot::error::TryRecvError::Closed) => {
                    self.pending = None;
                    self.response = json!({"error":"Connection closed"});
                }
                Err(_) => {
                    ui.spinner();
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }
        if !self.response.is_null() {
            ui.separator();
            for key in ["credential", "invitation"] {
                if let Some(value) = self.response[key].as_str() {
                    if ui.button(format!("Copy new {key}")).clicked() {
                        ui.ctx().copy_text(value.to_string());
                    }
                }
            }
            let mut redacted = self.response.clone();
            for key in ["credential", "invitation"] {
                if redacted[key].is_string() {
                    redacted[key] = json!("hidden");
                }
            }
            if let Some(rows) = redacted.as_array() {
                if let Some(first) = rows.first().and_then(Value::as_object) {
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        egui::Grid::new("records")
                            .striped(true)
                            .spacing([22., 10.])
                            .show(ui, |ui| {
                                for key in first.keys() {
                                    ui.strong(key);
                                }
                                ui.end_row();
                                for row in rows {
                                    for key in first.keys() {
                                        let value = &row[key];
                                        if let Some(text) = value.as_str() {
                                            ui.label(text);
                                        } else if value.is_null() {
                                            ui.label("—");
                                        } else {
                                            ui.label(value.to_string());
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                } else {
                    ui.label("No records found.");
                }
            } else {
                ui.monospace(serde_json::to_string_pretty(&redacted).unwrap_or_default());
            }
            if ui.button("Clear result").clicked() {
                self.response = Value::Null;
            }
        }
    }
    fn submit(&mut self) {
        if self.pending.is_some() {
            return;
        }
        self.response = Value::Null;
        let (tx, rx) = oneshot::channel();
        self.pending = Some(rx);
        let api = self.api.clone();
        let request = json!({"action":self.action,"organization":self.organization,"name":self.name,"role":self.role,
            "member":self.member,"group":self.group,"device":self.device,"hybrid":self.hybrid,"control":self.control,"sharing":self.sharing});
        tokio::spawn(async move {
            let response = if request["action"] == "health" {
                api.health().await
            } else {
                api.call(request).await
            };
            let _ = tx.send(response.map_err(|e| format!("{e:#}")));
        });
    }
}
