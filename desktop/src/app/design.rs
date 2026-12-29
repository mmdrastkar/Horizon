use super::*;
use egui::{vec2, Align, FontId, Frame, Layout, Stroke, TextStyle};

const MINT: Color32 = Color32::from_rgb(130, 223, 208);
const INK: Color32 = Color32::from_rgb(13, 32, 48);

// The 2400px panorama includes a vertical separator at source x=1700.
// Upload the adjoining spans as one continuous texture so linear sampling
// cannot blend in that separator at fractional window scales.
fn panorama_pixels() -> egui::ColorImage {
    const WIDTH: usize = 2400;
    const SEPARATOR: usize = 1700;
    let art = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/dusk.png"))
        .expect("embedded panorama");
    assert_eq!(art.width as usize, WIDTH);
    let height = art.height as usize;
    let mut pixels = Vec::with_capacity((WIDTH - 1) * height);
    for row in art.rgba.as_chunks::<{ WIDTH * 4 }>().0 {
        for span in [&row[..SEPARATOR * 4], &row[(SEPARATOR + 1) * 4..]] {
            pixels.extend(
                span.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&[r, g, b, a]| Color32::from_rgba_unmultiplied(r, g, b, a)),
            );
        }
    }
    egui::ColorImage {
        size: [WIDTH - 1, height],
        pixels,
    }
}

fn texture(ui: &Ui, name: &'static str, load: impl FnOnce() -> egui::ColorImage) -> TextureHandle {
    ui.ctx()
        .data(|storage| storage.get_temp(egui::Id::new(name)))
        .unwrap_or_else(|| {
            let pixels = load();
            let image = ui.ctx().load_texture(name, pixels, TextureOptions::LINEAR);
            ui.ctx()
                .data_mut(|storage| storage.insert_temp(egui::Id::new(name), image.clone()));
            image
        })
}

#[test]
fn panorama_has_no_vertical_separator() {
    let pixels = panorama_pixels();
    assert_eq!(pixels.size, [2399, 560]);
    assert_eq!(pixels.pixels.len(), 2399 * 560);
    let matching = pixels
        .pixels
        .as_chunks::<2399>()
        .0
        .iter()
        .filter(|row| row[1699] == row[1700])
        .count();
    // A few rows cross a mountain edge or a highlight on the lake.
    assert!(matching >= 500, "only {matching} matching rows");
}

pub(super) fn style(ui: &mut Ui) {
    let dark = ui.visuals().dark_mode;
    let style = ui.style_mut();
    style.spacing.item_spacing = vec2(12., 11.);
    style.spacing.button_padding = vec2(13., 8.);
    style.spacing.interact_size.y = 30.;
    for (kind, size) in [
        (TextStyle::Body, 15.),
        (TextStyle::Button, 15.),
        (TextStyle::Heading, 25.),
    ] {
        style.text_styles.insert(kind, FontId::proportional(size));
    }
    let v = &mut style.visuals;
    v.selection.bg_fill = if dark {
        Color32::from_rgb(31, 87, 87)
    } else {
        Color32::from_rgb(189, 234, 227)
    };
    v.selection.stroke.color = if dark { MINT } else { INK };
    v.widgets.inactive.weak_bg_fill = if dark {
        Color32::from_rgb(38, 55, 72)
    } else {
        Color32::from_rgb(222, 231, 237)
    };
    v.widgets.hovered.weak_bg_fill = if dark {
        Color32::from_rgb(53, 77, 95)
    } else {
        Color32::from_rgb(198, 222, 231)
    };
    v.extreme_bg_color = if dark {
        Color32::from_rgb(9, 18, 28)
    } else {
        Color32::WHITE
    };
    v.override_text_color = Some(if dark {
        Color32::from_rgb(219, 230, 240)
    } else {
        INK
    });
}

pub(super) fn developer_credit(ui: &mut Ui) {
    let mark = texture(ui, "kyden-studio", || {
        let logo =
            eframe::icon_data::from_png_bytes(include_bytes!("../../assets/kyden-studio.png"))
                .expect("embedded Kyden Studio mark");
        egui::ColorImage::from_rgba_unmultiplied(
            [logo.width as usize, logo.height as usize],
            &logo.rgba,
        )
    });
    let (surface, accent) = if ui.visuals().dark_mode {
        (Color32::from_rgb(24, 38, 54), MINT)
    } else {
        (Color32::WHITE, Color32::from_rgb(0, 106, 102))
    };
    let background = ui.painter().add(egui::Shape::Noop);
    let card = Frame::new().inner_margin(16).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((mark.id(), mark.size_vec2() / 3.)).alt_text("Kyden Studio"));
            ui.add_space(6.);
            ui.vertical(|ui| {
                ui.add_space(if ui.available_width() < 335. { 4. } else { 14. });
                ui.spacing_mut().item_spacing = vec2(0., 5.);
                ui.label(RichText::new("Developer").size(14.).color(accent));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.;
                    ui.visuals_mut().hyperlink_color = ui.visuals().text_color();
                    let text = |s: &str| RichText::new(s).size(17.);
                    ui.label(text("Built by "));
                    ui.hyperlink_to(text("Mohammad Rastkar"), "https://github.com/mmdrastkar");
                    ui.label(text(" · "));
                    ui.hyperlink_to(
                        text("Kyden Studio"),
                        "https://www.instagram.com/kydenstudio/",
                    );
                });
            });
        });
    });
    ui.painter()
        .set(background, curve::surface(card.response.rect, 30., surface));
}

#[test]
fn developer_links_open_the_right_profiles() {
    use egui::{Event, Modifiers, PointerButton, RawInput};
    for (name, url) in [
        ("Mohammad Rastkar", "https://github.com/mmdrastkar"),
        ("Kyden Studio", "https://www.instagram.com/kydenstudio/"),
    ] {
        let ctx = egui::Context::default();
        let render = |events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(960., 650.),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        style(ui);
                        developer_credit(ui);
                    });
                },
            )
        };
        render(vec![]);
        let frame = render(vec![]);
        let pos = frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == name => {
                    // Wrapped inline text includes the preceding labels in its layout width.
                    Some(t.pos + t.galley.rows[0].rect.center().to_vec2())
                }
                _ => None,
            })
            .expect("visible developer link");
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        render(vec![Event::PointerMoved(pos)]);
        render(vec![click(true)]);
        let out = render(vec![click(false)]);
        assert!(out
            .platform_output
            .commands
            .iter()
            .any(|cmd| matches!(cmd, egui::OutputCommand::OpenUrl(link) if link.url == url)));
    }
}

#[test]
fn developer_credit_fits_both_themes() {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        for width in [540., 960.] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    vec2(width, 410.),
                )),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(Frame::new().inner_margin(26))
                    .show(ctx, |ui| {
                        style(ui);
                        let bounds = ui.available_rect_before_wrap();
                        developer_credit(ui);
                        assert!(bounds.contains_rect(ui.min_rect()));
                    });
            });
        }
    }
}

pub(super) fn action(ui: &mut Ui, text: &str) -> bool {
    let background = ui.painter().add(egui::Shape::Noop);
    let response = ui
        .add(
            egui::Button::new(RichText::new(text).color(INK).strong())
                .frame(false)
                .min_size(vec2(128., 42.)),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if response.is_pointer_button_down_on() {
        Color32::from_rgb(98, 195, 182)
    } else if response.hovered() || response.has_focus() {
        Color32::from_rgb(163, 243, 225)
    } else {
        MINT
    };
    ui.painter()
        .set(background, curve::surface(response.rect, 18., fill));
    response.clicked()
}
impl Desktop {
    pub(super) fn navigation(&mut self, ui: &mut Ui) {
        let logo = texture(ui, "horizon-mark", || {
            let icon =
                eframe::icon_data::from_png_bytes(include_bytes!("../../assets/horizon.png"))
                    .expect("embedded logo");
            egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            )
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 7.;
            ui.image((logo.id(), vec2(38., 38.)));
            ui.label(RichText::new(NAME).strong().size(24.));
            ui.add_space(15.);
            ui.add_enabled_ui(!self.picking(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (page, label) in [
                        (Page::Home, "Home"),
                        (Page::Company, "Organization"),
                        (Page::Settings, "Settings"),
                        (Page::About, "History & about"),
                    ] {
                        if ui.selectable_label(self.page == page, label).clicked() {
                            self.page = page;
                            self.error.clear();
                        }
                    }
                });
            });
        });
    }

    pub(super) fn home(&mut self, ui: &mut Ui) {
        let art = texture(ui, "horizon-dusk", panorama_pixels);
        let width = ui.available_width();
        let height = (width * 0.235).clamp(136., 265.);
        let (banner, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
        ui.painter().add(curve::panorama(banner, art.id()));
        let painter = ui.painter();
        let start = banner.left_center() + vec2(if width < 640. { 20. } else { 36. }, 0.);
        painter.text(
            start - vec2(0., 23.),
            egui::Align2::LEFT_CENTER,
            "REMOTE SUPPORT",
            FontId::proportional(13.),
            MINT,
        );
        painter.text(
            start + vec2(0., 14.),
            egui::Align2::LEFT_CENTER,
            "Start a session",
            FontId::proportional(if width < 640. { 29. } else { 40. }),
            Color32::WHITE,
        );
        ui.add_space(7.);
        let count = if width >= 660. { 2 } else { 1 };
        ui.columns(count, |cols| {
            for (i, (page, title, body, button)) in [
                (
                    Page::Host,
                    "Share this screen",
                    "Preview a display, then invite someone to help. You approve access.",
                    "Get help",
                ),
                (
                    Page::Viewer,
                    "Join a session",
                    "Connect to another computer with a one-time invitation.",
                    "Provide support",
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let col = &mut cols[i % count];
                let surface = if self.dark {
                    Color32::from_rgb(24, 38, 54)
                } else {
                    Color32::WHITE
                };
                let background = col.painter().add(egui::Shape::Noop);
                let card = Frame::new().inner_margin(24).show(col, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(32., 28.), egui::Sense::hover());
                        let line = Stroke::new(
                            2_f32,
                            if self.dark {
                                MINT
                            } else {
                                Color32::from_rgb(0, 106, 102)
                            },
                        );
                        let c = rect.center();
                        let p = ui.painter();
                        p.rect_stroke(
                            egui::Rect::from_center_size(c - vec2(0., 3.), vec2(27., 18.)),
                            3,
                            line,
                            egui::StrokeKind::Inside,
                        );
                        if page == Page::Host {
                            p.line_segment([c + vec2(0., 6.), c + vec2(0., 11.)], line);
                            p.line_segment([c + vec2(-7., 11.), c + vec2(7., 11.)], line);
                        } else {
                            p.add(egui::Shape::convex_polygon(
                                vec![c, c + vec2(5., 15.), c + vec2(8., 9.), c + vec2(16., 7.)],
                                line.color,
                                Stroke::new(1.5_f32, surface),
                            ));
                        }
                        ui.label(RichText::new(title).strong().size(22.));
                    });
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 52.),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_min_height(52.);
                            ui.label(body);
                        },
                    );
                    if ui
                        .vertical_centered_justified(|ui| action(ui, button))
                        .inner
                    {
                        self.page = page;
                        self.gate.state = State::Idle;
                    }
                });
                col.painter()
                    .set(background, curve::surface(card.response.rect, 36., surface));
            }
        });
        ui.add_space(6.);
        ui.label(
            RichText::new(
                "Compare device fingerprints with the other person before you approve access.",
            )
            .size(14.)
            .color(if self.dark {
                Color32::from_rgb(164, 184, 202)
            } else {
                Color32::from_rgb(67, 86, 102)
            }),
        );
    }
}
