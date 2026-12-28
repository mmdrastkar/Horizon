use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke};

// A cubic superellipse has zero curvature at both axes, so each corner
// joins the adjacent straight edges with continuous curvature.
fn outline(rect: Rect, reach: f32) -> Vec<Pos2> {
    let radius = reach.min(rect.width() / 2.).min(rect.height() / 2.);
    let inset = rect.shrink(radius);
    let mut points = Vec::with_capacity(84);
    for (center, direction) in [
        (inset.right_top(), vec2(1., -1.)),
        (inset.right_bottom(), vec2(1., 1.)),
        (inset.left_bottom(), vec2(-1., 1.)),
        (inset.left_top(), vec2(-1., -1.)),
    ] {
        for step in 0..=20 {
            let (sin, cos) = (step as f32 * std::f32::consts::FRAC_PI_2 / 20.).sin_cos();
            let scale = radius / (sin.powi(3) + cos.powi(3)).cbrt();
            let offset = if direction.x == direction.y {
                vec2(cos, sin)
            } else {
                vec2(sin, cos)
            };
            points.push(center + direction * offset * scale);
        }
    }
    points
}

pub(super) fn surface(rect: Rect, reach: f32, fill: Color32) -> Shape {
    Shape::convex_polygon(outline(rect, reach), fill, Stroke::NONE)
}

pub(super) fn panorama(rect: Rect, texture: egui::TextureId) -> Shape {
    let mut mesh = egui::Mesh::with_texture(texture);
    let points = outline(rect, 42.);
    let count = points.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.center(),
        uv: pos2(0.5, 0.5),
        color: Color32::WHITE,
    });
    for (i, pos) in points.into_iter().enumerate() {
        let uv = (pos - rect.min) / rect.size();
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: uv.to_pos2(),
            color: Color32::WHITE,
        });
        mesh.add_triangle(0, i as u32 + 1, (i as u32 + 1) % count + 1);
    }
    Shape::mesh(mesh)
}
