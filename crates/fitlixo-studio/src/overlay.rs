use fitlixo_core::domain::string_vault::{sid, sv};
use gpui::{
    App, Bounds, Context, IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled,
    Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, prelude::*,
    px, size,
};

use crate::components;
use crate::state::AppState;
use crate::theme;

pub struct CompanionOverlay {
    state: AppState,
}

impl CompanionOverlay {
    pub fn new(_cx: &mut Context<Self>) -> Self {
        Self {
            state: AppState::new(),
        }
    }
}

impl Render for CompanionOverlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cur_fps = self.state.f1_settings.get("DARNER_MENU_FPS").to_string();
        let cur_dlss = self.state.f1_settings.get("DARNER_MENU_DLSS").to_string();
        let cur_fg = self
            .state
            .f1_settings
            .get("DARNER_MENU_FRAMEGEN")
            .to_string();

        let fps_opts = vec![
            ("Uncapped".to_string(), "none".to_string()),
            ("120".to_string(), "120".to_string()),
            ("60".to_string(), "60".to_string()),
            ("30".to_string(), "30".to_string()),
        ];

        let dlss_opts = vec![
            ("Quality".to_string(), sv(sid::DLSS_QUALITY).to_string()),
            ("Balanced".to_string(), sv(sid::DLSS_BALANCED).to_string()),
            ("Mode 1".to_string(), sv(sid::DLSS_PERF).to_string()),
            ("Mode 2".to_string(), sv(sid::DLSS_ULTRA_PERF).to_string()),
            ("DLAA".to_string(), sv(sid::DLSS_DLAA).to_string()),
            ("Off".to_string(), sv(sid::DLSS_OFF).to_string()),
        ];

        let fg_opts = vec![
            ("Off".to_string(), "off".to_string()),
            ("2x".to_string(), "2".to_string()),
            ("3x".to_string(), "3".to_string()),
            ("4x".to_string(), "4".to_string()),
        ];

        div()
            .size_full()
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_cyan())
            .rounded_xl()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::EXTRA_BOLD)
                            .text_color(theme::accent_magenta())
                            .child(sv(sid::HUD_TITLE)),
                    )
                    .child(components::pill("LIVE SYNC", theme::status_ok())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(format!(
                        "{} ({} MiB VRAM)  |  GPU Interop: {}",
                        self.state.rig.cuda_uma.gpu_name,
                        self.state.rig.cuda_uma.vram_mb,
                        if self.state.rig.cuda_uma.uva_interop_eligible {
                            "Ready"
                        } else {
                            "Standard"
                        }
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("FPS Limit"),
                            )
                            .child(components::segmented_selector(
                                "ov-fps",
                                &fps_opts,
                                &cur_fps,
                                cx,
                                |this, v, _| {
                                    this.state.set_f1_value("DARNER_MENU_FPS", &v);
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("Upscaler"),
                            )
                            .child(components::segmented_selector(
                                "ov-dlss",
                                &dlss_opts,
                                &cur_dlss,
                                cx,
                                |this, v, _| {
                                    this.state.set_f1_value("DARNER_MENU_DLSS", &v);
                                },
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child("Frame Gen"),
                            )
                            .child(components::segmented_selector(
                                "ov-fg",
                                &fg_opts,
                                &cur_fg,
                                cx,
                                |this, v, _| {
                                    this.state.set_f1_value("DARNER_MENU_FRAMEGEN", &v);
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .mt_1()
                    .child(
                        components::primary_button("ov-bkp", "Backup Saves").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.state.backup_saves_now();
                                cx.notify();
                            },
                        )),
                    )
                    .child(components::danger_button("ov-close", "Close").on_click(
                        |_, window, _| {
                            window.remove_window();
                        },
                    )),
            )
    }
}

pub fn open_overlay_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(520.0), px(280.0)), cx);
    let _ = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::PopUp,
            window_background: WindowBackgroundAppearance::Transparent,
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(sv(sid::HUD_TITLE).into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        |_, cx| cx.new(CompanionOverlay::new),
    );
}
