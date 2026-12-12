//! Compact build library. Every tile owns a fixed footprint and can wrap.
use crate::model::Build;
use eframe::egui::{self, Color32, RichText, Vec2};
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
pub fn covers(ctx: &egui::Context) -> [egui::TextureHandle; 3] {
    [
        (
            "build-update28",
            include_bytes!("../../public/builds/update28.png").as_slice(),
        ),
        (
            "build-update23",
            include_bytes!("../../public/builds/update22.png").as_slice(),
        ),
        ("build-update22",include_bytes!("../../public/builds/update22.png").as_slice()),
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
    covers: &[egui::TextureHandle; 3],
    selected: Build,
    installed: [bool; 3],
    busy: bool,
) -> Option<Action> {
    use crate::design::{self, Icon};
    let mut action = None;
    let cover = (ui.ctx().content_rect().width() * 0.145).clamp(136., 200.);
    let scale = cover / 136.;
    let version_labels = ["28", "23", "22"].map(|label| {
        ui.painter().layout_no_wrap(label.into(), design::bold(20. * scale), Color32::WHITE)
    });
    // A right-corner triangle must contain the text's width PLUS height,
    // including top/right padding and clearance from the diagonal.
    let badge_side = version_labels.iter().map(|label| label.size().x + label.size().y)
        .fold(0_f32, f32::max) + 18. * scale;
    ui.add_space(3.);
    ui.label(
        RichText::new("Your builds")
            .font(design::bold(19.))
            .color(design::MUTED),
    );
    ui.add_space(21.);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(22. * scale, 20.);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true), |ui| {
            for (index, build) in Build::ALL.into_iter().enumerate() {
                ui.allocate_ui_with_layout(
                    Vec2::new(cover + 6., cover + 55.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(cover + 6.);
                        ui.spacing_mut().item_spacing = Vec2::new(5., 4.);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::splat(cover), egui::Sense::hover());
                        let response = ui
                            .put(
                                rect,
                                egui::Image::new((covers[index].id(), rect.size()))
                                    .corner_radius(5)
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_text(if build==Build::Update23 {"Update 23 beta: install and launch. Temporary lobbies require a verified U23 worker and are not enabled yet."}else{"Click to select · Double-click or press Enter to launch"});
                        response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,format!("{}: {}",build.title(),if installed[index]{"Installed"}else{"Available on Steam"})));
                        let p = ui.painter();
                        let x = rect.right();
                        let y = rect.top();
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                egui::pos2(x - badge_side, y),
                                egui::pos2(x - 5., y),
                                egui::pos2(x, y + 5.),
                                egui::pos2(x, y + badge_side),
                            ],
                            Color32::from_rgb(13, 25, 42),
                            egui::Stroke::NONE,
                        ));
                        // Both states share the same bounds; paint after the badge
                        // so its corner cannot cover or shift the frame.
                        if selected == build {
                            p.rect_stroke(
                                rect,
                                5,
                                egui::Stroke::new(2_f32, design::CYAN),
                                egui::StrokeKind::Inside,
                            );
                        } else {
                            p.rect_stroke(
                                rect,
                                5,
                                egui::Stroke::new(1_f32, if response.has_focus(){design::CYAN}else{Color32::from_rgb(79, 96, 119)}),
                                egui::StrokeKind::Inside,
                            );
                        }
                        p.galley(
                            egui::pos2(x - 6. * scale - version_labels[index].size().x, y + 4. * scale),
                            version_labels[index].clone(),
                            Color32::WHITE,
                        );
                        let center = rect.center().x;
                        let logo = egui::pos2(center, rect.bottom() - 39. * scale);
                        let font = egui::FontId::new(
                            24. * scale,
                            egui::FontFamily::Name("cover-bold".into()),
                        );
                        p.text(
                            logo + Vec2::new(0., 1.),
                            egui::Align2::CENTER_CENTER,
                            "PAVLOV",
                            font.clone(),
                            Color32::from_black_alpha(120),
                        );
                        p.text(
                            logo,
                            egui::Align2::CENTER_CENTER,
                            "PAVLOV",
                            font,
                            Color32::WHITE,
                        );
                        p.text(
                            egui::pos2(center + 1., rect.bottom() - 18. * scale + 1.),
                            egui::Align2::CENTER_CENTER,
                            "VR",
                            design::bold(14. * scale),
                            Color32::from_black_alpha(150),
                        );
                        p.text(
                            egui::pos2(center, rect.bottom() - 18. * scale),
                            egui::Align2::CENTER_CENTER,
                            "VR",
                            design::bold(14. * scale),
                            design::CYAN,
                        );
                        if response.clicked() {
                            action = Some(Action::Select(build));
                        }
                        let keyboard_launch=response.has_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter));
                        if response.has_focus()&&ui.input(|input|input.key_pressed(egui::Key::Space)){action=Some(Action::Select(build));}
                        if (response.double_clicked()||keyboard_launch) && !busy {
                            action = Some(Action::Launch(build));
                        }
                        ui.add_space(3.);
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(build.title()).size(15.).color(design::TEXT),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .clicked()
                            {
                                action = Some(Action::Select(build));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let more = design::button(
                                        ui,
                                        ("build-menu", index),
                                        Vec2::new(23., 22.),
                                        Icon::More,
                                        "Build options",
                                    );
                                    egui::Popup::menu(&more).show(|ui| {
                                        for (label, intent, enabled) in [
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
                                                .add_enabled(enabled, egui::Button::new(label))
                                                .clicked()
                                            {
                                                action = Some(intent);
                                                ui.close();
                                            }
                                        }
                                    });
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            if installed[index] {
                                let (r, _) =
                                    ui.allocate_exact_size(Vec2::splat(13.), egui::Sense::hover());
                                design::paint(ui.painter(), r, Icon::Check, design::CYAN);
                            }
                            ui.label(
                                RichText::new(if build==Build::Update23 {if installed[index] {"Installed - Beta"}else{"Available - Beta"}} else if installed[index] {
                                    "Installed"
                                } else {
                                    "Available on Steam"
                                })
                                .size(13.)
                                .color(design::MUTED),
                            );
                        });
                    },
                );
            }
            ui.allocate_ui_with_layout(
                Vec2::new(cover + 6., cover + 55.),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::splat(cover), egui::Sense::click());
                    response.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,true,"Add a game build"));
                    if response.hovered() {
                        ui.painter()
                            .rect_filled(rect, 5, Color32::from_white_alpha(8));
                    }
                    design::rounded_dashes(
                        ui.painter(),
                        rect,
                        if response.hovered() {
                            design::CYAN
                        } else {
                            Color32::from_rgb(80, 101, 127)
                        },
                    );
                    design::paint(
                        ui.painter(),
                        egui::Rect::from_center_size(
                            rect.center() - Vec2::new(0., 11.),
                            Vec2::splat(25.),
                        ),
                        Icon::Plus,
                        design::MUTED,
                    );
                    ui.painter().text(
                        rect.center() + Vec2::new(0., 24.),
                        egui::Align2::CENTER_CENTER,
                        "Add build",
                        egui::FontId::proportional(14.),
                        design::MUTED,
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
        crate::design::install_fonts(&ctx);
        let covers = covers(&ctx);
        for width in [360., 640., 920., 1448., 1920.] {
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
                        show(ui, &covers, Build::Update28, [true, true, true], false);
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
