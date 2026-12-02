//! Compact build library. Every tile owns a fixed footprint and can wrap.
use crate::model::Build;
use eframe::egui::{self, Color32, RichText, Vec2};
const ACCENT: Color32 = Color32::from_rgb(83, 177, 197);
const INK: Color32 = Color32::from_rgb(222, 232, 242);
const MUTED: Color32 = Color32::from_rgb(151, 169, 187);
#[derive(Clone, Copy)]
pub enum Action {
    Select(Build),
    Launch(Build),
    Maps(Build),
    Folder(Build),
    Repair(Build),
    Manage(Build),
    Add,
}
pub fn covers(ctx: &egui::Context) -> [egui::TextureHandle; 2] {
    [
        (
            "build-update28",
            include_bytes!("../../public/builds/update28.png").as_slice(),
        ),
        (
            "build-update22",
            include_bytes!("../../public/builds/update22.png").as_slice(),
        ),
    ]
    .map(|(name, bytes)| {
        let image = image::load_from_memory(bytes)
            .expect("Bundled build cover is invalid")
            .thumbnail(384, 384)
            .to_rgba8();
        ctx.load_texture(
            name,
            egui::ColorImage::from_rgba_unmultiplied(
                [image.width() as usize, image.height() as usize],
                image.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        )
    })
}
pub fn show(
    ui: &mut egui::Ui,
    covers: &[egui::TextureHandle; 2],
    selected: Build,
    installed: [bool; 2],
    busy: bool,
) -> Option<Action> {
    let mut action = None;
    ui.add_space(10.);
    ui.label(RichText::new("Your builds").size(18.).strong());
    ui.add_space(18.);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(20., 18.);
        ui.horizontal_wrapped(|ui| {
            for (index, build) in Build::ALL.into_iter().enumerate() {
                ui.allocate_ui_with_layout(
                    Vec2::new(144., 190.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(144.);
                        ui.spacing_mut().item_spacing = Vec2::new(6., 4.);
                        let (rect, response) =
                            ui.allocate_exact_size(Vec2::splat(136.), egui::Sense::click());
                        let response =
                            response.on_hover_text("Click to select · Double-click to launch");
                        let painter = ui.painter();
                        painter.image(
                            covers[index].id(),
                            rect,
                            egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)),
                            Color32::WHITE,
                        );
                        painter.rect_stroke(
                            rect,
                            3,
                            egui::Stroke::new(
                                if selected == build { 2_f32 } else { 1_f32 },
                                if selected == build || response.hovered() {
                                    ACCENT
                                } else {
                                    Color32::from_rgb(58, 76, 96)
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        let badge = egui::Rect::from_min_size(
                            rect.right_top() - Vec2::new(35., 0.),
                            Vec2::new(35., 28.),
                        );
                        painter.rect_filled(
                            badge,
                            0,
                            Color32::from_rgba_unmultiplied(12, 23, 36, 225),
                        );
                        painter.text(
                            badge.center(),
                            egui::Align2::CENTER_CENTER,
                            if build == Build::Update28 { "28" } else { "22" },
                            egui::FontId::proportional(19.),
                            Color32::WHITE,
                        );
                        painter.text(
                            rect.left_bottom() + Vec2::new(10., -12.),
                            egui::Align2::LEFT_BOTTOM,
                            "PAVLOV",
                            egui::FontId::proportional(19.),
                            Color32::WHITE,
                        );
                        if response.clicked() {
                            action = Some(Action::Select(build));
                        }
                        if response.double_clicked() && !busy {
                            action = Some(Action::Launch(build));
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Label::new(RichText::new(build.title()).strong())
                                        .sense(egui::Sense::click()),
                                )
                                .clicked()
                            {
                                action = Some(Action::Select(build));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.menu_button("⋮", |ui| {
                                        for (text, value, enabled) in [
                                            ("Manage maps", Action::Maps(build), !busy),
                                            (
                                                "Open folder",
                                                Action::Folder(build),
                                                installed[index],
                                            ),
                                            (
                                                "Repair installation",
                                                Action::Repair(build),
                                                installed[index] && !busy,
                                            ),
                                            ("Manage builds", Action::Manage(build), !busy),
                                        ] {
                                            if ui
                                                .add_enabled(enabled, egui::Button::new(text))
                                                .clicked()
                                            {
                                                action = Some(value);
                                                ui.close();
                                            }
                                        }
                                    });
                                },
                            );
                        });
                        ui.label(
                            RichText::new(if installed[index] {
                                "✓ Installed"
                            } else {
                                "Available on Steam"
                            })
                            .small()
                            .color(if installed[index] {
                                ACCENT
                            } else {
                                MUTED
                            }),
                        );
                    },
                );
            }
            ui.allocate_ui_with_layout(
                Vec2::new(144., 190.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(136.), egui::Sense::click());
                    if response.hovered() {
                        ui.painter()
                            .rect_filled(rect, 2, Color32::from_rgb(24, 38, 52));
                    }
                    let corners = [
                        rect.left_top(),
                        rect.right_top(),
                        rect.right_bottom(),
                        rect.left_bottom(),
                        rect.left_top(),
                    ];
                    ui.painter().extend(egui::Shape::dashed_line(
                        &corners,
                        egui::Stroke::new(
                            1_f32,
                            if response.hovered() {
                                ACCENT
                            } else {
                                Color32::from_rgb(76, 97, 119)
                            },
                        ),
                        5.,
                        4.,
                    ));
                    ui.painter().text(
                        rect.center() - Vec2::new(0., 10.),
                        egui::Align2::CENTER_CENTER,
                        "+",
                        egui::FontId::proportional(32.),
                        MUTED,
                    );
                    ui.painter().text(
                        rect.center() + Vec2::new(0., 24.),
                        egui::Align2::CENTER_CENTER,
                        "Add build",
                        egui::FontId::proportional(13.),
                        INK,
                    );
                    if response
                        .on_hover_text("Find and install another game build")
                        .clicked()
                    {
                        action = Some(Action::Add);
                    }
                },
            );
        });
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_library_wraps_without_horizontal_overflow() {
        let ctx = egui::Context::default();
        let covers = covers(&ctx);
        for width in [360., 640., 920.] {
            let mut bounds = egui::Rect::NOTHING;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(width, 700.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        show(ui, &covers, Build::Update28, [true, true], false);
                        bounds = ui.min_rect();
                    });
                },
            );
            assert!(
                bounds.right() <= width,
                "library overflows at {width}: {bounds:?}"
            );
            assert!(bounds.bottom() < 700., "wrapped tiles must remain usable");
        }
    }
}
