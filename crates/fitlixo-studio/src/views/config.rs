use std::path::PathBuf;

use fitlixo_core::domain::f1_settings::F1Preset;
use fitlixo_core::domain::string_vault::{sid, sv};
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
    SetPicturePage(u8),
    ApplyPreset(F1Preset),
    SetF1(&'static str, String),
    ResetF1,
    SelectProfile(String),
    ToggleFullscreen,
    ToggleSmartBootLock,
}

fn switch_setting<T: 'static>(
    state: &AppState,
    key: &'static str,
    label: &str,
    desc: &str,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, ConfigAction) + Copy + 'static,
) -> gpui::Stateful<gpui::Div> {
    let checked = state.f1_settings.get(key) == "1";
    let next_val = if checked { "0" } else { "1" };
    let mod_tag = if state.f1_settings.is_modified(key) {
        format!("{desc} • modified")
    } else {
        desc.to_string()
    };
    let mut sw = components::switch_control(
        gpui::SharedString::from(format!("f1-sw-{key}")),
        label.to_string(),
        mod_tag,
        checked,
        cx,
        move |this, _| {
            on_action(this, ConfigAction::SetF1(key, next_val.to_string()));
        },
    );
    let tip = crate::i18n::setting_tooltip(state.ui_lang, key);
    if !tip.is_empty() {
        sw = sw.tooltip(crate::i18n::make_tooltip(tip));
    }
    sw
}

fn segmented_setting<T: 'static>(
    state: &AppState,
    key: &'static str,
    label: &str,
    options: Vec<(String, String)>,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, ConfigAction) + Copy + 'static,
) -> gpui::Stateful<gpui::Div> {
    let cur = state.f1_settings.get(key).to_string();
    let modified = state.f1_settings.is_modified(key);
    let lang = state.ui_lang;
    let tip = crate::i18n::setting_tooltip(lang, key);
    let opts_with_tips: Vec<(String, String, Option<String>)> = options
        .into_iter()
        .map(|(lbl, val)| {
            let opt_tip = crate::i18n::option_tooltip(lang, key, &val).map(str::to_string);
            (lbl, val, opt_tip)
        })
        .collect();
    let mut row = div()
        .id(gpui::SharedString::from(format!("cfg-row-{key}")))
        .w_full()
        .min_w_0()
        .p_2p5()
        .rounded_lg()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(if modified {
            theme::accent_gold()
        } else {
            theme::border_subtle()
        })
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::text_primary())
                .child(label.to_string()),
        )
        .child(components::segmented_selector_with_tips(
            Box::leak(format!("f1-seg-{key}").into_boxed_str()),
            &opts_with_tips,
            &cur,
            cx,
            move |this, val, _| {
                on_action(this, ConfigAction::SetF1(key, val));
            },
        ));
    if !tip.is_empty() {
        row = row.tooltip(crate::i18n::make_tooltip(tip));
    }
    row
}

fn opts_plain(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(l, v)| ((*l).to_string(), (*v).to_string()))
        .collect()
}

pub fn render_config<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, ConfigAction) + Copy + 'static,
) -> impl IntoElement {
    let sub = state.config_subtab;
    let subtabs = [
        (ConfigSubTab::Picture, sv(sid::CFG_SUB_PICTURE)),
        (ConfigSubTab::Lighting, sv(sid::CFG_SUB_LIGHTING)),
        (ConfigSubTab::Memory, sv(sid::CFG_SUB_MEMORY)),
        (ConfigSubTab::FrameGen, sv(sid::CFG_SUB_FRAMEGEN)),
        (ConfigSubTab::DisplayStats, sv(sid::CFG_SUB_DISPLAY)),
        (ConfigSubTab::ControlsBindings, sv(sid::CFG_SUB_CONTROLS)),
        (ConfigSubTab::Advanced, sv(sid::CFG_SUB_ADVANCED)),
        (ConfigSubTab::LaunchProfiles, sv(sid::CFG_SUB_PROFILES)),
    ];

    let cur_preset = state.f1_settings.get("DARNER_MENU_PRESET").to_string();
    let preset_opts = vec![
        (
            sv(sid::CFG_PRESET_LOWEST).to_string(),
            F1Preset::Tier1MaxFps.as_str().to_string(),
        ),
        (
            sv(sid::CFG_PRESET_LOW).to_string(),
            F1Preset::Low.as_str().to_string(),
        ),
        (
            sv(sid::CFG_PRESET_MED).to_string(),
            F1Preset::Medium.as_str().to_string(),
        ),
        (
            sv(sid::CFG_PRESET_HIGH).to_string(),
            F1Preset::High.as_str().to_string(),
        ),
        (
            sv(sid::CFG_PRESET_VHIGH).to_string(),
            F1Preset::VeryHigh.as_str().to_string(),
        ),
        (
            sv(sid::CFG_PRESET_MAX).to_string(),
            F1Preset::Max.as_str().to_string(),
        ),
    ];

    let console_opts = vec![
        (
            sv(sid::PROF_LABEL_HIGH).to_string(),
            sv(sid::CLI_CONSOLE_HIGH).to_string(),
        ),
        (
            sv(sid::PROF_LABEL_COMPACT).to_string(),
            sv(sid::CLI_CONSOLE_COMPACT).to_string(),
        ),
    ];

    let dlss_opts = vec![
        ("Quality".to_string(), sv(sid::DLSS_QUALITY).to_string()),
        ("Balanced".to_string(), sv(sid::DLSS_BALANCED).to_string()),
        (
            sv(sid::DLSS_LABEL_PERF).to_string(),
            sv(sid::DLSS_PERF).to_string(),
        ),
        (
            sv(sid::DLSS_LABEL_ULTRA).to_string(),
            sv(sid::DLSS_ULTRA_PERF).to_string(),
        ),
        ("Native AA".to_string(), sv(sid::DLSS_DLAA).to_string()),
        ("Off".to_string(), sv(sid::DLSS_OFF).to_string()),
    ];

    let picture_page = state.config_picture_page.clamp(0, 1);
    let picture_page_opts = vec![
        ("Quality & Resolution".to_string(), 0u8),
        ("Upscaling & Ray Tracing".to_string(), 1u8),
    ];

    let body = match sub {
        ConfigSubTab::Picture => {
            let page_body = if picture_page == 0 {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .p_2p5()
                            .rounded_lg()
                            .bg(theme::bg_surface())
                            .border_1()
                            .border_color(theme::border_subtle())
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary())
                                    .child("Graphics Quality Tier"),
                            )
                            .child(components::segmented_selector(
                                "cfg-preset",
                                &preset_opts,
                                &cur_preset,
                                cx,
                                move |this, val, _| {
                                    on_action(
                                        this,
                                        ConfigAction::ApplyPreset(F1Preset::from_str_loose(&val)),
                                    );
                                },
                            )),
                    )
                    .child(segmented_setting(
                        state,
                        "DARNER_MENU_CONSOLE",
                        sv(sid::CFG_CONSOLE_TARGET),
                        console_opts,
                        cx,
                        on_action,
                    ))
                    .child(segmented_setting(
                        state,
                        "DARNER_MENU_RES",
                        sv(sid::CFG_RES_PRIMARY),
                        opts_plain(&[
                            ("720p", "720"),
                            ("1080p", "1080"),
                            ("1080p→1440p", "1080to1440"),
                            ("1440p", "1440"),
                            ("4K", "4k"),
                        ]),
                        cx,
                        on_action,
                    ))
                    .child(segmented_setting(
                        state,
                        "DARNER_MENU_S_RES",
                        sv(sid::CFG_RES_COMPACT),
                        opts_plain(&[
                            ("720p", "720"),
                            ("626p", "626"),
                            ("540p", "540"),
                            ("360p", "360"),
                        ]),
                        cx,
                        on_action,
                    ))
                    .child(segmented_setting(
                        state,
                        "DARNER_MENU_FPS",
                        "Frame Rate Cap",
                        opts_plain(&[
                            ("Uncapped", "none"),
                            ("120", "120"),
                            ("60", "60"),
                            ("30", "30"),
                        ]),
                        cx,
                        on_action,
                    ))
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(segmented_setting(
                        state,
                        "DARNER_MENU_DLSS",
                        sv(sid::CFG_UPSCALER_MODE),
                        dlss_opts,
                        cx,
                        on_action,
                    ))
                    .child(segmented_setting(
                        state,
                        "DARNER_DLSS_PRESET",
                        "Upscaler Model Revision",
                        opts_plain(&[
                            ("Default", "default"),
                            ("Auto", "auto"),
                            ("K", "k"),
                            ("J", "j"),
                            ("M", "m"),
                            ("L", "l"),
                        ]),
                        cx,
                        on_action,
                    ))
                    .child(switch_setting(
                        state,
                        "DARNER_HW_RT",
                        "Hardware Ray Tracing",
                        "Enable hardware acceleration structures where supported",
                        cx,
                        on_action,
                    ))
                    .child(switch_setting(
                        state,
                        "DARNER_BVH_BUILDER",
                        "GPU BVH Builder",
                        "Build ray-tracing geometry structures asynchronously on GPU",
                        cx,
                        on_action,
                    ))
                    .child(segmented_setting(
                        state,
                        "DARNER_ADAPTER",
                        "Display GPU Adapter",
                        opts_plain(&[("Auto", "auto"), ("GPU 0", "0"), ("GPU 1", "1")]),
                        cx,
                        on_action,
                    ))
            };

            div()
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
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_cyan())
                                .child("PICTURE PAGE"),
                        )
                        .child(components::segmented_selector(
                            "cfg-pic-page",
                            &picture_page_opts,
                            &picture_page,
                            cx,
                            move |this, p, _| {
                                on_action(this, ConfigAction::SetPicturePage(p));
                            },
                        )),
                )
                .child(page_body)
        }

        ConfigSubTab::Lighting => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(segmented_setting(
                state,
                "DARNER_AMBIENT",
                "Ambient Light Estimate",
                opts_plain(&[("0.8", "0.8"), ("1.0", "1"), ("0.5", "0.5"), ("Off", "off")]),
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_SHADOW_LIFT",
                "Shadow Tone Floor",
                opts_plain(&[("0", "0"), ("0.06", "0.06"), ("0.12", "0.12"), ("0.21", "0.21"), ("0.30", "0.3")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_PROBE_NEUTRAL",
                "Neutral Probe Lighting",
                "Clamp indirect bounce probe tint",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_AMBIENT_SPECULAR",
                "Specular Reflection Estimate",
                "Estimate secondary reflection passes cleanly",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_AMBIENT_AIR",
                "Atmospheric Fog Cap",
                opts_plain(&[("0.5", "0.5"), ("0.75", "0.75"), ("1.0", "1"), ("1.5", "1.5"), ("None", "none")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_WATER_LIGHT",
                "Water Lighting Passes",
                "Enable water surface bounce shading",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_LEAVE_OUT",
                "Skip Heavy Post Passes",
                "Bypass redundant heat/face full-screen passes",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_PAINTED_EVERY",
                "Texture Re-Paint Interval",
                opts_plain(&[("Off", "off"), ("Every 4", "4"), ("Every 1", "1")]),
                cx,
                on_action,
            )),

        ConfigSubTab::Memory => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(segmented_setting(
                state,
                "DARNER_VRAM_BUDGET_MB",
                "Video Memory Pool (MB)",
                opts_plain(&[
                    ("Auto", "auto"),
                    ("4 GB", "4096"),
                    ("6 GB", "6144"),
                    ("8 GB", "8192"),
                    ("10 GB", "10240"),
                    ("12 GB", "12288"),
                ]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_SOFT_VIEWS",
                "Non-Blocking Descriptor Views",
                "Reduce camera-cut frame hitches",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_TEXTURE_NO_WAIT",
                "Asynchronous Texture Staging",
                "Avoid stalling command submission on background uploads",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_WC_NO_BACK",
                "Skip Large CPU Readbacks",
                "Keep large staging pools GPU-resident",
                cx,
                on_action,
            )),

        ConfigSubTab::FrameGen => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(segmented_setting(
                state,
                "DARNER_MENU_FRAMEGEN",
                "Frame Multiplier",
                opts_plain(&[("Off", "off"), ("2x", "2"), ("3x", "3"), ("4x", "4"), ("5x", "5"), ("6x", "6")]),
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_MENU_FG_TYPE",
                "Frame Gen Backend",
                opts_plain(&[("Auto", "auto"), ("DLSS", "dlss"), ("FSR 3", "fsr3"), ("FSR 4", "fsr4")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_MOVIE_GATE",
                "Pause During Cutscenes",
                "Temporarily bypass interpolation in pre-rendered video",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_MFG_UNLOCKER",
                "Multi-Frame Mod (RTX 20/30)",
                "Load installed unlocker module before device initialization",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_FORCE_MFG_RTX40",
                "Force 3x Multiplier (RTX 40)",
                "Override native hardware cap when mod is enabled",
                cx,
                on_action,
            )),

        ConfigSubTab::DisplayStats => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(switch_setting(
                state,
                "DARNER_ADVISOR",
                "Framerate Limiter Telemetry",
                "Display live CPU/GPU bottleneck indicator",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_FPS_LINE",
                "Compact Top FPS Counter",
                "Show minimal frame timing banner at top of screen",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_FULLSCREEN",
                "Borderless Fullscreen",
                "Match native monitor resolution without window borders",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_HDR",
                "HDR Output",
                "Request 10-bit wide color swapchain",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_PANEL",
                "Detailed Telemetry Panel",
                "Enable extended CPU/GPU/VRAM overlay metrics",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_PANEL_SEE",
                "HUD Opacity Fade",
                opts_plain(&[("Solid", "0"), ("25%", "25"), ("50%", "50"), ("75%", "75")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_PANEL_GRAPHS",
                "Frametime History Graphs",
                "Render rolling GPU/CPU latency charts inside overlay",
                cx,
                on_action,
            ))
            .child(components::two_col_row(
                switch_setting(
                    state,
                    "DARNER_PANEL_FPS",
                    "Panel: FPS Counter",
                    "Include FPS readout in F3 stats overlay",
                    cx,
                    on_action,
                ),
                switch_setting(
                    state,
                    "DARNER_PANEL_PICTURE",
                    "Panel: Picture Metrics",
                    "Display active internal & output resolutions",
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                switch_setting(
                    state,
                    "DARNER_PANEL_GPU",
                    "Panel: GPU Timing",
                    "Show host GPU frame execution time",
                    cx,
                    on_action,
                ),
                switch_setting(
                    state,
                    "DARNER_PANEL_GAME",
                    "Panel: Game Simulation",
                    "Show game simulation & thread timings",
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                switch_setting(
                    state,
                    "DARNER_PANEL_MEMORY",
                    "Panel: Memory Allocation",
                    "Show RAM & VRAM pool headroom counters",
                    cx,
                    on_action,
                ),
                switch_setting(
                    state,
                    "DARNER_PANEL_CPU",
                    "Panel: CPU Utilization",
                    "Show host CPU worker utilization",
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                switch_setting(
                    state,
                    "DARNER_PANEL_SPECS",
                    "Panel: Hardware Specs",
                    "Show GPU & driver telemetry header",
                    cx,
                    on_action,
                ),
                switch_setting(
                    state,
                    "DARNER_PANEL_COST",
                    "Panel: Pass Breakdown",
                    "Show per-pass cost accounting",
                    cx,
                    on_action,
                ),
            )),

        ConfigSubTab::ControlsBindings => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(segmented_setting(
                state,
                "DARNER_CONTROLS",
                "Active Input Mode",
                opts_plain(&[
                    ("Auto", "auto"),
                    ("Keyboard", "keyboard"),
                    ("Gamepad", "gamepad"),
                    ("DualSense", "dualsense"),
                ]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_NATIVE_MOUSE",
                "Raw 1:1 Mouse Input",
                "Direct hardware delta aiming without acceleration curve",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_MENU_MOUSE",
                "Cursor in Menus & Map",
                "Allow pointer navigation inside UI overlays",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_MNK",
                "Custom Key Mapping File",
                "Load local bindings.ini key remaps",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_VEHICLE_AUTO_CENTER",
                "Camera Auto-Center",
                "Re-center trailing camera automatically during movement",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_IME_ENGLISH",
                "Force English IME Input",
                "Lock keyboard virtual input layout to English ASCII",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_MENU_PAD",
                "Controller Passthrough Mode",
                opts_plain(&[("Off", "off"), ("Direct", "on")]),
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_PROMPTS",
                "Button Icon Prompts",
                opts_plain(&[
                    ("Auto", "auto"),
                    ("ABXY", "xbox"),
                    ("Keyboard", "keyboard"),
                    ("Symbolic", "playstation"),
                ]),
                cx,
                on_action,
            ))
            .child(
                div()
                    .mt_1()
                    .p_2p5()
                    .rounded_lg()
                    .bg(theme::bg_surface())
                    .border_1()
                    .border_color(theme::border_subtle())
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(format!(
                        "Active bindings.ini: Move={}/{}/{}/{}  |  Primary={}  Secondary={}  Sens={}",
                        state.key_bindings.entries.get("MoveUp").map(String::as_str).unwrap_or("W"),
                        state.key_bindings.entries.get("MoveLeft").map(String::as_str).unwrap_or("A"),
                        state.key_bindings.entries.get("MoveDown").map(String::as_str).unwrap_or("S"),
                        state.key_bindings.entries.get("MoveRight").map(String::as_str).unwrap_or("D"),
                        state.key_bindings.entries.get("RT").map(String::as_str).unwrap_or("Mouse1"),
                        state.key_bindings.entries.get("LT").map(String::as_str).unwrap_or("Mouse2"),
                        state.key_bindings.entries.get("Sensitivity").map(String::as_str).unwrap_or("0.135"),
                    )),
            ),

        ConfigSubTab::Advanced => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(switch_setting(
                state,
                "DARNER_EARLY_DEPTH",
                "Early Z Depth Optimization",
                "Skip pixel shading behind opaque geometry",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_RELAY",
                "Compute Relay Mode",
                opts_plain(&[("2 (Default)", "2"), ("1", "1"), ("0", "0")]),
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_CARD_STEPS",
                "GPU Step Granularity",
                opts_plain(&[("2", "2"), ("1", "1"), ("0", "0")]),
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_INDIRECT_BATCH",
                "Indirect Execute Batching",
                opts_plain(&[("2", "2"), ("1", "1"), ("0", "0")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_THIN",
                "Compact Command Lists",
                "Use lightweight wrapper path where supported",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_JOIN_PARTS",
                "Copy Merge Threshold",
                opts_plain(&[("8", "8"), ("1", "1")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_PLACED_FILLS",
                "Placed Resource Zero-Fills",
                "Track placed heap initializations strictly",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_NARROW_BARRIERS",
                "Narrow Subresource Barriers",
                "Tighten state transitions per subresource",
                cx,
                on_action,
            ))
            .child(segmented_setting(
                state,
                "DARNER_CARD_BUFFERS_MIN_KB",
                "GPU Buffer Resident Floor",
                opts_plain(&[("64 KB", "64"), ("256 KB", "256"), ("1024 KB", "1024")]),
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_PORT_CONSTANTS",
                "Fast-Path Root Constants",
                "Forward constant updates via ring buffers",
                cx,
                on_action,
            ))
            .child(switch_setting(
                state,
                "DARNER_ASYNC_SUBMIT",
                "Asynchronous Queue Submit",
                "Offload queue submission onto dedicated worker thread",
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
                .map(|(k, v)| (v.display_name.clone(), k.clone()))
                .collect();

            div()
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .p_2p5()
                        .rounded_lg()
                        .bg(theme::bg_surface())
                        .border_1()
                        .border_color(theme::border_subtle())
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary())
                                .child("Active Launch Profile"),
                        )
                        .child(components::segmented_selector(
                            "cfg-profile-sel",
                            &profile_keys,
                            &state.lockfile.active_profile,
                            cx,
                            move |this, val, _| {
                                on_action(this, ConfigAction::SelectProfile(val));
                            },
                        )),
                )
                .child(components::switch_control(
                    "sw-prof-fs",
                    "Launch Fullscreen",
                    "Pass borderless fullscreen launch flag",
                    active.fullscreen,
                    cx,
                    move |this, _| on_action(this, ConfigAction::ToggleFullscreen),
                ))
                .child(components::switch_control(
                    "sw-prof-sbl",
                    "Fast Boot Certification",
                    "Skip repeated shader warmup when binary and packages are unchanged",
                    state.lockfile.shader_accel.smart_boot_lock,
                    cx,
                    move |this, _| on_action(this, ConfigAction::ToggleSmartBootLock),
                ))
                .child(
                    div()
                        .p_3()
                        .rounded_lg()
                        .bg(theme::bg_surface())
                        .border_1()
                        .border_color(theme::border_subtle())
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
            components::card()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Runtime Configuration"),
                        )
                        .child(
                            div().text_xs().text_color(theme::text_muted()).child(
                                "All changes save immediately to runtime configuration files.",
                            ),
                        ),
                )
                .child(
                    components::danger_button("btn-reset-f1", "Reset Defaults").on_click(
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
                        .px_3()
                        .py_1p5()
                        .rounded_lg()
                        .cursor_pointer()
                        .border_1()
                        .border_color(if active {
                            theme::border_cyan()
                        } else {
                            theme::border_subtle()
                        })
                        .bg(if active {
                            theme::bg_elevated()
                        } else {
                            theme::bg_surface()
                        })
                        .text_xs()
                        .font_weight(if active {
                            gpui::FontWeight::BOLD
                        } else {
                            gpui::FontWeight::MEDIUM
                        })
                        .text_color(if active {
                            theme::text_primary()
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
