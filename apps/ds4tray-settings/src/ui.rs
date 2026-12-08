//! The window itself (egui, `glow` backend).

use std::sync::Arc;
use std::time::{Duration, Instant};

use app_core::statusfile::{StatusFile, status_path, unix_now};
use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, ProgressBar, RichText, TextStyle,
    Vec2,
};

use crate::model::{Header, header};

/// How often the status file is read.
const REFRESH: Duration = Duration::from_millis(500);
/// Below this the battery bar turns amber (the tray's default threshold).
const LOW_BATTERY: u8 = 20;
const AMBER: Color32 = Color32::from_rgb(214, 158, 20);
const FONT_NAME: &str = "segoe-ui";

/// Opens the window and runs until it is closed.
///
/// # Errors
///
/// When the window cannot be created.
pub fn run(font: Vec<u8>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("DS4Tray settings")
            .with_inner_size([380.0, 230.0])
            .with_resizable(false)
            .with_maximize_button(false),
        ..Default::default()
    };
    eframe::run_native(
        "DS4Tray settings",
        options,
        Box::new(move |cc| {
            install_font(&cc.egui_ctx, font);
            Ok(Box::new(Settings::new()))
        }),
    )
}

fn install_font(ctx: &egui::Context, bytes: Vec<u8>) {
    let mut fonts = FontDefinitions::empty();
    fonts
        .font_data
        .insert(FONT_NAME.to_owned(), Arc::new(FontData::from_owned(bytes)));
    // The window never draws monospace text, but egui expects the family to exist.
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![FONT_NAME.to_owned()]);
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(21.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Proportional),
            ),
        ]
        .into();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    });
}

struct Settings {
    header: Header,
    last_read: Option<Instant>,
}

impl Settings {
    fn new() -> Self {
        Self {
            header: Header::TrayNotRunning,
            last_read: None,
        }
    }

    fn refresh(&mut self) {
        if self.last_read.is_some_and(|t| t.elapsed() < REFRESH) {
            return;
        }
        self.last_read = Some(Instant::now());
        let file = status_path().and_then(|p| StatusFile::read(&p));
        self.header = header(file.as_ref(), unix_now());
    }
}

impl eframe::App for Settings {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.refresh();
        egui::CentralPanel::default()
            .frame(egui::Frame::central_panel(&ctx.style()).inner_margin(22.0))
            .show(ctx, |ui| {
                show_header(ui, &self.header);
                ui.add_space(14.0);
                ui.separator();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Lightbar color and profiles are not editable here yet. \
                         Use config.toml: tray menu, Open config.",
                    )
                    .weak()
                    .small(),
                );
            });
        ctx.request_repaint_after(REFRESH);
    }
}

fn show_header(ui: &mut egui::Ui, header: &Header) {
    match header {
        Header::Connected {
            name,
            detail,
            battery,
        } => {
            ui.heading(name);
            ui.label(RichText::new(detail).weak());
            if let Some(percent) = *battery {
                ui.add_space(4.0);
                let fill = if percent <= LOW_BATTERY {
                    AMBER
                } else {
                    ui.visuals().selection.bg_fill
                };
                ui.add(
                    ProgressBar::new(f32::from(percent) / 100.0)
                        .desired_height(6.0)
                        .desired_width(220.0)
                        .fill(fill),
                );
            }
        }
        Header::NoController => {
            ui.heading("No controller connected");
            ui.label(
                RichText::new("Plug it in with a data cable, or hold PS to switch it on.").weak(),
            );
        }
        Header::Problem { what, next } => {
            ui.heading("DS4Tray cannot work yet");
            ui.label(what);
            ui.label(RichText::new(*next).weak());
        }
        Header::TrayNotRunning => {
            ui.heading("DS4Tray is not running");
            ui.label(RichText::new("Start DS4Tray to see your controller here.").weak());
        }
    }
}
