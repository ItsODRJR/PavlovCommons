//! Drawn UI symbols avoid platform font fallback and stay sharp at any DPI.
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
pub const CYAN: Color32 = Color32::from_rgb(42, 213, 225);
pub const TEXT: Color32 = Color32::from_rgb(226, 234, 246);
pub const MUTED: Color32 = Color32::from_rgb(162, 177, 198);
#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Maps,
    Folder,
    More,
    Check,
    Chevron,
    Plus,
    Brand,
    Close,
    Maximize,
    Minimize,
    Info,
}
pub fn bold(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("ui-bold".into()))
}
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let root = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:/Windows".into())
        .join("Fonts");
    for (key, file) in [
        ("ui-regular", "segoeui.ttf"),
        ("ui-bold", "segoeuib.ttf"),
        ("cover-bold", "ariblk.ttf"),
    ] {
        if let Ok(data) = std::fs::read(root.join(file)) {
            fonts
                .font_data
                .insert(key.into(), egui::FontData::from_owned(data).into());
            fonts
                .families
                .insert(egui::FontFamily::Name(key.into()), vec![key.into()]);
        }
    }
    if fonts.font_data.contains_key("ui-regular") {
        fonts
            .families
            .get_mut(&egui::FontFamily::Proportional)
            .unwrap()
            .insert(0, "ui-regular".into());
    }
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    for key in ["ui-bold", "cover-bold"] {
        fonts
            .families
            .entry(egui::FontFamily::Name(key.into()))
            .or_insert_with(|| fallback.clone());
    }
    ctx.set_fonts(fonts);
}
pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let point = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let stroke = egui::Stroke::new((r.width() / 12.).clamp(1.2, 2.), color);
    let line = |points: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            points.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    let poly = |points: &[(f32, f32)]| {
        p.add(egui::Shape::convex_polygon(
            points.iter().map(|&(x, y)| point(x, y)).collect(),
            color,
            egui::Stroke::NONE,
        ));
    };
    match icon {
        Icon::Play => poly(&[(0.25, 0.15), (0.85, 0.5), (0.25, 0.85)]),
        Icon::Maps => {
            line(&[
                (0.07, 0.38),
                (0.5, 0.15),
                (0.93, 0.38),
                (0.5, 0.61),
                (0.07, 0.38),
            ]);
            line(&[(0.07, 0.56), (0.5, 0.79), (0.93, 0.56)]);
            line(&[(0.07, 0.74), (0.5, 0.97), (0.93, 0.74)]);
        }
        Icon::Folder => line(&[
            (0.1, 0.85),
            (0.1, 0.2),
            (0.4, 0.2),
            (0.52, 0.34),
            (0.9, 0.34),
            (0.9, 0.85),
            (0.1, 0.85),
        ]),
        Icon::More => {
            for y in [0.2, 0.5, 0.8] {
                p.circle_filled(point(0.5, y), r.width() * 0.085, color);
            }
        }
        Icon::Check => line(&[(0.12, 0.52), (0.38, 0.78), (0.9, 0.22)]),
        Icon::Chevron => line(&[(0.17, 0.35), (0.5, 0.68), (0.83, 0.35)]),
        Icon::Plus => {
            line(&[(0.5, 0.15), (0.5, 0.85)]);
            line(&[(0.15, 0.5), (0.85, 0.5)]);
        }
        Icon::Brand => {
            poly(&[(0.06, 0.88), (0.46, 0.12), (0.66, 0.12), (0.26, 0.88)]);
            poly(&[(0.4, 0.88), (0.8, 0.12), (0.99, 0.12), (0.59, 0.88)]);
            poly(&[(0.34, 0.56), (0.45, 0.35), (0.75, 0.35), (0.64, 0.56)]);
        }
        Icon::Close => {
            line(&[(0.2, 0.2), (0.8, 0.8)]);
            line(&[(0.8, 0.2), (0.2, 0.8)]);
        }
        Icon::Maximize => {
            p.rect_stroke(
                r.shrink(r.width() * 0.2),
                1,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Minimize => line(&[(0.15, 0.5), (0.85, 0.5)]),
        Icon::Info => {
            p.circle_stroke(r.center(), r.width() * 0.39, stroke);
            p.circle_filled(point(0.5, 0.3), r.width() * 0.045, color);
            line(&[(0.5, 0.45), (0.5, 0.72)]);
        }
    }
}
pub fn button(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash,
    size: Vec2,
    icon: Icon,
    tip: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let response = response.on_hover_text(tip);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), tip));
    let _ = id;
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, 4, Color32::from_white_alpha(15));
    }
    paint(
        ui.painter(),
        Rect::from_center_size(rect.center(), Vec2::splat(17.)),
        icon,
        TEXT,
    );
    response
}
pub fn labeled_button(
    ui: &mut egui::Ui,
    text: &str,
    icon: Icon,
    primary: bool,
    size: Vec2,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), text));
    let ink = if primary {
        Color32::from_rgb(8, 24, 34)
    } else {
        TEXT
    };
    if primary || response.hovered() {
        ui.painter().rect_filled(
            rect,
            4,
            if primary {
                CYAN
            } else {
                Color32::from_white_alpha(12)
            },
        );
    }
    let icon_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 23., rect.center().y),
        Vec2::splat(18.),
    );
    paint(ui.painter(), icon_rect, icon, ink);
    ui.painter().text(
        Pos2::new(rect.left() + 41., rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        if primary {
            bold(15.)
        } else {
            egui::FontId::proportional(15.)
        },
        ink,
    );
    response
}
pub fn background(p: &egui::Painter, r: Rect) {
    let mut mesh = egui::Mesh::default();
    for (pos, color) in [
        (r.left_top(), Color32::from_rgb(17, 28, 47)),
        (r.right_top(), Color32::from_rgb(12, 21, 37)),
        (r.right_bottom(), Color32::from_rgb(10, 17, 30)),
        (r.left_bottom(), Color32::from_rgb(12, 21, 37)),
    ] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
}

pub fn rounded_dashes(p: &egui::Painter, r: Rect, color: Color32) {
    let mut points = Vec::new();
    let radius = 5.;
    for (center, start) in [
        (r.left_top() + Vec2::splat(radius), std::f32::consts::PI),
        (
            r.right_top() + Vec2::new(-radius, radius),
            std::f32::consts::PI * 1.5,
        ),
        (r.right_bottom() - Vec2::splat(radius), 0.),
        (
            r.left_bottom() + Vec2::new(radius, -radius),
            std::f32::consts::FRAC_PI_2,
        ),
    ] {
        for step in 0..=8 {
            let angle = start + step as f32 / 8. * std::f32::consts::FRAC_PI_2;
            points.push(center + Vec2::new(angle.cos(), angle.sin()) * radius);
        }
    }
    points.push(points[0]);
    p.extend(egui::Shape::dashed_line(
        &points,
        egui::Stroke::new(1_f32, color),
        5.,
        4.,
    ));
}
