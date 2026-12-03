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
        div()
            .size_full()
            .bg(theme::bg_surface())
            .border_1()
            .border_color(theme::border_neon())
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
                            .child("FITLIXO STUDIO // COMPANION HUD"),
                    )
                    .child(components::pill("LIVE SYNC", theme::status_ok())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(format!(
                        "GPU: {} ({} MiB)  |  CUDA UVA: {}",
                        self.state.rig.cuda_uma.gpu_name,
                        self.state.rig.cuda_uma.vram_mb,
                        if self.state.rig.cuda_uma.uva_interop_eligible {
                            "READY"
                        } else {
                            "OFF"
                        }
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        components::secondary_button(
                            "ov-fps",
                            format!("FPS Cap: {}", self.state.f1_settings.get("DARNER_MENU_FPS")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state
                                .cycle_f1_setting("DARNER_MENU_FPS", &["none", "120", "60", "30"]);
                            cx.notify();
                        })),
                    )
                    .child(
                        components::secondary_button(
                            "ov-dlss",
                            format!("DLSS: {}", self.state.f1_settings.get("DARNER_MENU_DLSS")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.cycle_f1_setting(
                                "DARNER_MENU_DLSS",
                                &[
                                    "quality",
                                    "balanced",
                                    "performance",
                                    "ultraperformance",
                                    "dlaa",
                                    "off",
                                ],
                            );
                            cx.notify();
                        })),
                    )
                    .child(
                        components::secondary_button(
                            "ov-fg",
                            format!("FG: {}", self.state.f1_settings.get("DARNER_MENU_FRAMEGEN")),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.cycle_f1_setting(
                                "DARNER_MENU_FRAMEGEN",
                                &["off", "2", "3", "4", "5", "6"],
                            );
                            cx.notify();
                        })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .mt_2()
                    .child(
                        components::primary_button("ov-bkp", "Backup Saves").on_click(cx.listener(
                            |this, _, _, cx| {
                                this.state.backup_saves_now();
                                cx.notify();
                            },
                        )),
                    )
                    .child(components::danger_button("ov-close", "Close HUD").on_click(
                        |_, window, _| {
                            window.remove_window();
                        },
                    )),
            )
    }
}

pub fn open_overlay_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(460.0), px(250.0)), cx);
    let _ = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::PopUp,
            window_background: WindowBackgroundAppearance::Transparent,
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("FitLixo Studio — Companion HUD".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        |_, cx| cx.new(CompanionOverlay::new),
    );
}
