use gpui::{Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

use crate::components;
use crate::state::{AppState, FolderTarget};
use crate::theme;

#[derive(Debug, Clone, Copy)]
pub enum OnboardingAction {
    PickFolder(FolderTarget),
    RefreshDoctor,
    DownloadDarner,
}

pub fn render_onboarding<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, OnboardingAction) + Copy + 'static,
) -> impl IntoElement {
    let pkg_str = state
        .lockfile
        .package_dir
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(Not set — pick your GDK package folder in Explorer)".to_string());

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            components::neon_card()
                .child(div().text_lg().font_weight(gpui::FontWeight::BOLD).text_color(theme::text_primary()).child("Guided Onboarding & Explorer Setup"))
                .child(div().text_xs().text_color(theme::text_muted()).child("Select your folders using Windows Explorer. Package integrity is verified automatically.")),
        )
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_cyan()).child("1. GDK Package Folder"))
                .child(div().text_xs().text_color(theme::text_primary()).child(pkg_str))
                .child(
                    components::secondary_button("pick-pkg", "Browse in Explorer...")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, OnboardingAction::PickFolder(FolderTarget::PackageDir));
                            cx.notify();
                        })),
                ),
        )
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_magenta()).child("2. Runtime & Data Directories"))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!("Darner Dir: {}", state.lockfile.darner.darner_dir.display())))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!("XMem Dir: {}", state.lockfile.xmem.xmem_dir.display())))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!("SourceLayer Dir: {}", state.lockfile.source_layer.source_dir.display())))
                .child(div().text_xs().text_color(theme::text_muted()).child(format!("Data / Saves: {}", state.lockfile.data_dir.display())))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            components::secondary_button("pick-darner", "Darner Folder...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, OnboardingAction::PickFolder(FolderTarget::DarnerDir));
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("pick-xmem", "XMem Folder...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, OnboardingAction::PickFolder(FolderTarget::XMemDir));
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("pick-src", "SourceLayer Folder...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, OnboardingAction::PickFolder(FolderTarget::SourceDir));
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("pick-data", "Data Folder...")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, OnboardingAction::PickFolder(FolderTarget::DataDir));
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(
            components::card()
                .child(div().text_sm().font_weight(gpui::FontWeight::BOLD).text_color(theme::accent_gold()).child("3. Provision & Diagnostics"))
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(
                            components::primary_button("prov-darner", "Download Prebuilt Darner")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, OnboardingAction::DownloadDarner);
                                    cx.notify();
                                })),
                        )
                        .child(
                            components::secondary_button("prov-doctor", "Re-run Rig Doctor & CUDA UVA")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, OnboardingAction::RefreshDoctor);
                                    cx.notify();
                                })),
                        ),
                ),
        )
}
