use super::Desktop;
use eframe::egui::{Context, Event, Key, PointerButton, Rect};
use horizon::protocol::{Input, Message};

fn special(key: Key) -> Option<u8> {
    Some(match key {
        Key::Backspace => 8,
        Key::Tab => 9,
        Key::Enter => 13,
        Key::Escape => 27,
        Key::PageUp => 33,
        Key::PageDown => 34,
        Key::End => 35,
        Key::Home => 36,
        Key::ArrowLeft => 37,
        Key::ArrowUp => 38,
        Key::ArrowRight => 39,
        Key::ArrowDown => 40,
        Key::Delete => 46,
        _ => return None,
    })
}
impl Desktop {
    pub(super) fn forward(&mut self, ctx: &Context, rect: Rect) {
        let (events, over) = ctx.input(|i| {
            (
                i.events.clone(),
                i.pointer.hover_pos().is_some_and(|p| rect.contains(p)),
            )
        });
        let movement = |pos: egui::Pos2| Input::Move {
            x: ((pos.x - rect.left()) / rect.width() * 65535.0).round() as u16,
            y: ((pos.y - rect.top()) / rect.height() * 65535.0).round() as u16,
        };
        let mut pending_move = None;
        for e in events {
            let input = match e {
                Event::PointerMoved(pos) if rect.contains(pos) => {
                    pending_move = Some(movement(pos));
                    continue;
                }
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } if rect.contains(pos) || !pressed => {
                    if rect.contains(pos) {
                        pending_move = Some(movement(pos));
                    }
                    let button = match button {
                        PointerButton::Primary => 0,
                        PointerButton::Secondary => 1,
                        PointerButton::Middle => 2,
                        _ => continue,
                    };
                    Input::Button {
                        button,
                        down: pressed,
                    }
                }
                Event::MouseWheel { delta, .. } if over && delta.y != 0.0 => {
                    Input::Scroll(if delta.y > 0.0 { 120 } else { -120 })
                }
                Event::Text(text) if over => Input::Text(text),
                Event::Key {
                    key,
                    pressed,
                    repeat: false,
                    ..
                } if over || !pressed => {
                    let Some(code) = special(key) else { continue };
                    Input::Key {
                        key: code,
                        down: pressed,
                    }
                }
                Event::WindowFocused(false) => {
                    self.end(
                        ctx,
                        Some("Control ended when the viewer lost focus.".into()),
                    );
                    return;
                }
                _ => continue,
            };
            if let Some(event) = pending_move.take() {
                self.send(
                    ctx,
                    Message::Input {
                        epoch: self.viewer_epoch,
                        event,
                    },
                );
            }
            if input.valid() {
                self.send(
                    ctx,
                    Message::Input {
                        epoch: self.viewer_epoch,
                        event: input,
                    },
                );
            }
        }
        if let Some(event) = pending_move {
            self.send(
                ctx,
                Message::Input {
                    epoch: self.viewer_epoch,
                    event,
                },
            );
        }
    }
}
use eframe::egui;
