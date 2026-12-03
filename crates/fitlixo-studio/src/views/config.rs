use std::path::PathBuf;

use fitlixo_core::domain::f1_settings::F1Preset;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div,
};

use crate::components;
use crate::state::{AppState, ConfigSubTab};
use crate::theme;

#[derive(Debug, Clone)]
pub enum ConfigAction {
    SwitchSubTab(ConfigSubTab),
    ApplyPreset(F1Preset),
    CycleF1(&'static str, &'static [&'static str]),
    ResetF1,
    SelectProfile(String),
    ToggleFullscreen,
    ToggleSmartBootLock,
}

fn setting_row<T: 'static>(
    state: &AppState,
    key: &'static str,
    label: &'static str,
    options: &'static [&'static str],
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, ConfigAction) + Copy + 'static,
) -> gpui::Div {
    let val = state.f1_settings.get(key).to_string();
    let modified = state.f1_settings.is_modified(key);
    div()
        .flex()
        .items_center()
        .justify_between()
        .py_1p5()
        .px_2()
        .rounded_lg()
        .bg(theme::bg_surface())
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .child(label),
                )
                .child(div().text_xs().text_color(theme::text_muted()).child(key)),
        )
        .child(
            div()
                .id(gpui::SharedString::from(format!("f1-{key}")))
                .px_3()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .border_1()
                .border_color(if modified {
                    theme::accent_gold()
                } else {
                    theme::border_cyan()
                })
                .bg(theme::bg_elevated())
                .text_xs()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(if modified {
                    theme::accent_gold()
                } else {
                    theme::accent_cyan()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_action(this, ConfigAction::CycleF1(key, options));
                    cx.notify();
                }))
                .child(val),
        )
}

pub fn render_config<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, ConfigAction) + Copy + 'static,
) -> impl IntoElement {
    let sub = state.config_subtab;
    let subtabs = [
        (ConfigSubTab::Picture, "Picture & Presets"),
        (ConfigSubTab::Lighting, "Lighting"),
        (ConfigSubTab::Memory, "Memory"),
        (ConfigSubTab::FrameGen, "Frame Gen"),
        (ConfigSubTab::DisplayStats, "Display & F3 Stats"),
        (ConfigSubTab::ControlsBindings, "Controls & Bindings"),
        (ConfigSubTab::Advanced, "Advanced"),
        (ConfigSubTab::LaunchProfiles, "Launch Profiles"),
    ];

    let body = match sub {
        ConfigSubTab::Picture => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div().flex().flex_wrap().gap_2().mb_2().children(
                    [
                        (F1Preset::UltraPerformance, "ULTRA PERF"),
                        (F1Preset::Low, "LOW"),
                        (F1Preset::Medium, "MEDIUM"),
                        (F1Preset::High, "HIGH"),
                        (F1Preset::VeryHigh, "VERY HIGH"),
                        (F1Preset::Max, "MAX"),
                    ]
                    .into_iter()
                    .map(|(p, lbl)| {
                        components::secondary_button(
                            gpui::SharedString::from(format!("pre-{lbl}")),
                            lbl,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, ConfigAction::ApplyPreset(p));
                            cx.notify();
                        }))
                    }),
                ),
            )
            .child(setting_row(
                state,
                "DARNER_MENU_CONSOLE",
                "Console Profile",
                &["series-x", "series-s"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MENU_RES",
                "Series X Resolution",
                &["1440", "1080to1440", "4k"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MENU_S_RES",
                "Series S Resolution",
                &["720", "626", "540", "360"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MENU_DLSS",
                "DLSS Mode",
                &[
                    "quality",
                    "balanced",
                    "performance",
                    "ultraperformance",
                    "dlaa",
                    "off",
                ],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_DLSS_PRESET",
                "DLSS Model",
                &["default", "auto", "k", "j", "m", "l"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_HW_RT",
                "Hardware Ray Tracing",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_BVH_BUILDER",
                "BVH Builder (RT)",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MENU_FPS",
                "Frame Rate Cap",
                &["none", "120", "60", "30"],
                cx,
                on_action,
            )),

        ConfigSubTab::Lighting => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(setting_row(
                state,
                "DARNER_AMBIENT",
                "Light Estimate",
                &["0.8", "1", "0.5", "off"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_SHADOW_LIFT",
                "Gray Shadow Lift",
                &["0", "0.06", "0.12", "0.21", "0.3"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_PROBE_NEUTRAL",
                "Neutral Probe Light",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_AMBIENT_SPECULAR",
                "Reflection Estimate",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_AMBIENT_AIR",
                "Fog Cap",
                &["0.5", "0.6", "0.75", "1", "1.5", "2", "none"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_WATER_LIGHT",
                "Water Light",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_LEAVE_OUT",
                "Skip Face/Heat Passes",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_PAINTED_EVERY",
                "Repainted Textures",
                &["off", "4", "1"],
                cx,
                on_action,
            )),

        ConfigSubTab::Memory => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(setting_row(
                state,
                "DARNER_VRAM_BUDGET_MB",
                "Video Memory Limit (MB)",
                &["auto", "4096", "6144", "8192", "10240", "12288"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_SOFT_VIEWS",
                "Soft Views (No Cut Freezes)",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_TEXTURE_NO_WAIT",
                "Texture No Wait",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_WC_NO_BACK",
                "Skip Big Copy-Backs",
                &["1", "0"],
                cx,
                on_action,
            )),

        ConfigSubTab::FrameGen => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(setting_row(
                state,
                "DARNER_MENU_FRAMEGEN",
                "Frame Generation",
                &["off", "2", "3", "4", "5", "6"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MENU_FG_TYPE",
                "Frame Gen Type",
                &["auto", "dlss", "fsr3", "fsr4"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MOVIE_GATE",
                "Pause FG in Movies",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MFG_UNLOCKER",
                "MFG Unlocker (RTX 20/30 Mod)",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_FORCE_MFG_RTX40",
                "Force 3X on RTX 40 (Mod)",
                &["0", "1"],
                cx,
                on_action,
            )),

        ConfigSubTab::DisplayStats => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(setting_row(
                state,
                "DARNER_ADVISOR",
                "What Limits FPS (F2)",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_FPS_LINE",
                "FPS at Top",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_FULLSCREEN",
                "Fullscreen (Borderless)",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_HDR",
                "HDR Output",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_PANEL",
                "Stats Panel (F3)",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_PANEL_SEE",
                "Panel See-Through (%)",
                &["0", "25", "50", "75"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_PANEL_GRAPHS",
                "Panel Graphs",
                &["1", "0"],
                cx,
                on_action,
            )),

        ConfigSubTab::ControlsBindings => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(setting_row(
                state,
                "DARNER_CONTROLS",
                "Controls Mode",
                &["auto", "keyboard", "gamepad", "dualsense"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_NATIVE_MOUSE",
                "Native 1:1 Mouse Aiming",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MENU_MOUSE",
                "Mouse in Map & Menus",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_MNK",
                "Mouse & Keyboard (bindings.ini)",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_VEHICLE_AUTO_CENTER",
                "Vehicle Auto-Center",
                &["0", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_PROMPTS",
                "Button Prompts",
                &["auto", "xbox", "keyboard", "playstation"],
                cx,
                on_action,
            ))
            .child(
                div()
                    .mt_2()
                    .p_2()
                    .rounded_lg()
                    .bg(theme::bg_surface())
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(format!(
                        "bindings.ini: Move={}/{}/{}/{}  RT={}  LT={}  Sens={}",
                        state
                            .key_bindings
                            .entries
                            .get("MoveUp")
                            .map(String::as_str)
                            .unwrap_or("W"),
                        state
                            .key_bindings
                            .entries
                            .get("MoveLeft")
                            .map(String::as_str)
                            .unwrap_or("A"),
                        state
                            .key_bindings
                            .entries
                            .get("MoveDown")
                            .map(String::as_str)
                            .unwrap_or("S"),
                        state
                            .key_bindings
                            .entries
                            .get("MoveRight")
                            .map(String::as_str)
                            .unwrap_or("D"),
                        state
                            .key_bindings
                            .entries
                            .get("RT")
                            .map(String::as_str)
                            .unwrap_or("Mouse1"),
                        state
                            .key_bindings
                            .entries
                            .get("LT")
                            .map(String::as_str)
                            .unwrap_or("Mouse2"),
                        state
                            .key_bindings
                            .entries
                            .get("Sensitivity")
                            .map(String::as_str)
                            .unwrap_or("0.135"),
                    )),
            ),

        ConfigSubTab::Advanced => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(setting_row(
                state,
                "DARNER_EARLY_DEPTH",
                "Early Depth Test",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_RELAY",
                "Relay Stage",
                &["2", "1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_CARD_STEPS",
                "Card Steps",
                &["2", "1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_INDIRECT_BATCH",
                "Indirect Batch",
                &["2", "1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_THIN",
                "Thin Lists",
                &["1", "0"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_JOIN_PARTS",
                "Join Parts",
                &["8", "1"],
                cx,
                on_action,
            ))
            .child(setting_row(
                state,
                "DARNER_ASYNC_SUBMIT",
                "Async Submit",
                &["0", "1"],
                cx,
                on_action,
            )),

        ConfigSubTab::LaunchProfiles => {
            let active = state.lockfile.active_profile_cfg();
            let pkg_exe = state
                .lockfile
                .package_dir
                .as_deref()
                .map(|d| d.join(&state.lockfile.package_exe_name))
                .unwrap_or_else(|| PathBuf::from(r"D:\Packages\Title\app.exe"));
            let play_script = state
                .lockfile
                .source_layer
                .source_dir
                .join(&state.lockfile.source_layer.play_script_rel);
            let preview =
                active.build_powershell_command(&play_script, &pkg_exe, state.boot_certified);
            let profile_keys: Vec<(String, String)> = state
                .lockfile
                .profiles
                .iter()
                .map(|(k, v)| (k.clone(), v.display_name.clone()))
                .collect();

            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .children(profile_keys.into_iter().map(|(key, label)| {
                            let is_active = state.lockfile.active_profile == key;
                            let k_clone = key.clone();
                            div()
                                .id(gpui::SharedString::from(format!("prof-{key}")))
                                .px_3()
                                .py_1p5()
                                .rounded_lg()
                                .cursor_pointer()
                                .border_1()
                                .border_color(if is_active {
                                    theme::accent_magenta()
                                } else {
                                    theme::border_subtle()
                                })
                                .bg(if is_active {
                                    theme::bg_elevated()
                                } else {
                                    theme::bg_surface()
                                })
                                .text_xs()
                                .text_color(theme::text_primary())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, ConfigAction::SelectProfile(k_clone.clone()));
                                    cx.notify();
                                }))
                                .child(label)
                        })),
                )
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(
                            components::secondary_button(
                                "toggle-fs",
                                if active.fullscreen {
                                    "Fullscreen: ON"
                                } else {
                                    "Fullscreen: OFF"
                                },
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    on_action(this, ConfigAction::ToggleFullscreen);
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            components::secondary_button(
                                "toggle-sbl",
                                if state.lockfile.shader_accel.smart_boot_lock {
                                    "O(1) Smart Boot Lock: ON"
                                } else {
                                    "O(1) Smart Boot Lock: OFF"
                                },
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    on_action(this, ConfigAction::ToggleSmartBootLock);
                                    cx.notify();
                                },
                            )),
                        ),
                )
                .child(
                    div()
                        .p_3()
                        .rounded_lg()
                        .bg(theme::bg_surface())
                        .text_xs()
                        .text_color(theme::accent_cyan())
                        .child(preview),
                )
        }
    };

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            components::neon_card()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("9-Page F1 Settings & Profile Studio"),
                        )
                        .child(div().text_xs().text_color(theme::text_muted()).child(
                            "Synced live to darner-settings.txt. Amber = modified from default.",
                        )),
                )
                .child(
                    components::danger_button("btn-reset-f1", "Reset F1 Defaults").on_click(
                        cx.listener(move |this, _, _, cx| {
                            on_action(this, ConfigAction::ResetF1);
                            cx.notify();
                        }),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1p5()
                .children(subtabs.into_iter().map(|(tab, label)| {
                    let active = sub == tab;
                    div()
                        .id(gpui::SharedString::from(format!("sub-{label}")))
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .border_1()
                        .border_color(if active {
                            theme::accent_cyan()
                        } else {
                            theme::border_subtle()
                        })
                        .bg(if active {
                            theme::bg_elevated()
                        } else {
                            theme::bg_surface()
                        })
                        .text_xs()
                        .text_color(if active {
                            theme::accent_cyan()
                        } else {
                            theme::text_muted()
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, ConfigAction::SwitchSubTab(tab));
                            cx.notify();
                        }))
                        .child(label)
                })),
        )
        .child(components::card().child(body))
}
