use fitlixo_core::domain::f1_settings::F1Preset;
use fitlixo_core::domain::lockfile::RuntimeBackend;
use fitlixo_core::domain::string_vault::{sid, sv};
use fitlixo_core::services::provisioner::resolve_darner_home;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder, px,
};

use crate::components;
use crate::state::{AppState, FolderTarget};
use crate::theme;

#[derive(Debug, Clone)]
pub enum WizardAction {
    GoStep(u8),
    SetConfigPage(u8),
    SetF1(&'static str, String),
    RefreshDoctor,
    PickFolder(FolderTarget),
    SelectRuntime(RuntimeBackend),
    ApplyPreset(F1Preset),
    SetSourceBuild(bool),
    ToggleMfgUnlocker,
    ToggleDarnerPreload,
    ProbeRepos,
    ProvisionAll,
    CancelOperation,
    RunFastShaders,
    UnlockApp(bool),
    SetArtifactSource(crate::i18n::ArtifactSourceUi),
}

fn format_elapsed(secs: u64) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

fn opts_plain(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(l, v)| ((*l).to_string(), (*v).to_string()))
        .collect()
}

fn wiz_segmented<T: 'static>(
    state: &AppState,
    key: &'static str,
    label: &str,
    options: Vec<(String, String)>,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Stateful<gpui::Div> {
    let cur = state.f1_settings.get(key).to_string();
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
        .id(gpui::SharedString::from(format!("wiz-row-{key}")))
        .w_full()
        .min_w_0()
        .p_2()
        .rounded_lg()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(if state.f1_settings.is_modified(key) {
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
            Box::leak(format!("wiz-seg-{key}").into_boxed_str()),
            &opts_with_tips,
            &cur,
            cx,
            move |this, val, cx| {
                on_action(this, WizardAction::SetF1(key, val), cx);
            },
        ));
    if !tip.is_empty() {
        row = row.tooltip(crate::i18n::make_tooltip(tip));
    }
    row
}

fn wiz_switch<T: 'static>(
    state: &AppState,
    key: &'static str,
    label: &str,
    desc: &str,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Stateful<gpui::Div> {
    let checked = state.f1_settings.get(key) == "1";
    let next_val = if checked { "0" } else { "1" };
    let tip = crate::i18n::setting_tooltip(state.ui_lang, key);
    let mut sw = components::switch_control(
        gpui::SharedString::from(format!("wiz-sw-{key}")),
        label.to_string(),
        desc.to_string(),
        checked,
        cx,
        move |this, cx| {
            on_action(this, WizardAction::SetF1(key, next_val.to_string()), cx);
        },
    );
    if !tip.is_empty() {
        sw = sw.tooltip(crate::i18n::make_tooltip(tip));
    }
    sw
}

#[allow(clippy::too_many_arguments)]
fn editable_path_row<T: 'static>(
    id: &'static str,
    title: &str,
    path_str: &str,
    ready: bool,
    busy: bool,
    target: FolderTarget,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    div()
        .w_full()
        .min_w_0()
        .p_2p5()
        .rounded_lg()
        .bg(theme::bg_surface())
        .border_1()
        .border_color(theme::border_subtle())
        .flex()
        .items_center()
        .justify_between()
        .gap_2p5()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::text_primary())
                        .child(title.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(components::compact_text(path_str, 46)),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1p5()
                .child(components::pill(
                    if ready { "READY" } else { "SET" },
                    if ready {
                        theme::status_ok()
                    } else {
                        theme::status_warn()
                    },
                ))
                .child(if busy {
                    components::disabled_button(
                        gpui::SharedString::from(format!("{id}-locked")),
                        "Browse...",
                    )
                    .into_any_element()
                } else {
                    components::secondary_button(id, "Browse...")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, WizardAction::PickFolder(target), cx);
                            cx.notify();
                        }))
                        .into_any_element()
                }),
        )
}

pub fn render_wizard<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> impl IntoElement {
    let step = state.wizard_step.clamp(1, 6);
    let step_labels = [
        (1u8, "System"),
        (2u8, "Folders"),
        (3u8, "Vault Integrity"),
        (4u8, "Configuration"),
        (5u8, "Dependencies"),
        (6u8, "Shaders"),
    ];

    let header = div()
        .w_full()
        .px_6()
        .py_3()
        .bg(theme::bg_surface())
        .border_b_1()
        .border_color(theme::border_subtle())
        .flex()
        .flex_col()
        .gap_2p5()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                .text_color(theme::accent_magenta())
                                .child(sv(sid::APP_NAME)),
                        )
                        .child(components::pill("INITIAL SETUP", theme::accent_cyan())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .when(state.busy, |this| {
                            this.child(components::pill(
                                format!("WORKING {}", format_elapsed(state.elapsed_secs())),
                                theme::accent_gold(),
                            ))
                        })
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(format!("Step {step} of 6")),
                        ),
                ),
        )
        .child(
            div().flex().flex_wrap().gap_1p5().children(
                step_labels
                    .into_iter()
                    .map(|(n, label)| components::step_pill(n, label, n == step, n < step)),
            ),
        );

    let step_body = match step {
        1 => render_step1_system(state, cx, on_action),
        2 => render_step2_folders(state, cx, on_action),
        3 => render_step3_repos(state, cx, on_action),
        4 => render_step4_config(state, cx, on_action),
        5 => render_step5_deps(state, cx, on_action),
        _ => render_step6_shaders(state, cx, on_action),
    };

    let (can_advance, lock_reason) = state.can_advance_wizard_step(step);

    let back_control = if step > 1 {
        if state.busy {
            components::disabled_button("btn-wiz-back-locked", "← Back").into_any_element()
        } else {
            components::secondary_button("btn-wiz-back", "← Back")
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_action(this, WizardAction::GoStep(step - 1), cx);
                    cx.notify();
                }))
                .into_any_element()
        }
    } else {
        div().into_any_element()
    };

    let forward_control = match step {
        3 => {
            if state.busy {
                components::disabled_button("btn-wiz-probe-busy", "Verifying Boot Chain...")
                    .into_any_element()
            } else if can_advance {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        components::secondary_button("btn-wiz-probe-secondary", "Verify Integrity")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::ProbeRepos, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        components::primary_button("btn-wiz-next", "Continue →").on_click(
                            cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::GoStep(4), cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        components::primary_button("btn-wiz-probe-continue", "Verify Integrity")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::ProbeRepos, cx);
                                cx.notify();
                            })),
                    )
                    .child(components::disabled_button(
                        "btn-wiz-next-locked",
                        "Continue →",
                    ))
                    .into_any_element()
            }
        }
        5 => {
            if state.busy {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        components::danger_button("btn-wiz-cancel-footer", "Cancel").on_click(
                            cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::CancelOperation, cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(components::disabled_button(
                        "btn-wiz-next-locked",
                        "Continue →",
                    ))
                    .into_any_element()
            } else if can_advance {
                components::primary_button("btn-wiz-next", "Continue →")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, WizardAction::GoStep(6), cx);
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        components::primary_button(
                            "btn-wiz-install-footer",
                            "Install / Verify Dependencies",
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            on_action(this, WizardAction::ProvisionAll, cx);
                            cx.notify();
                        })),
                    )
                    .child(components::disabled_button(
                        "btn-wiz-next-locked",
                        "Continue →",
                    ))
                    .into_any_element()
            }
        }
        6 => {
            if state.busy {
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        components::danger_button("btn-wiz-cancel-step6-footer", "Cancel")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::CancelOperation, cx);
                                cx.notify();
                            })),
                    )
                    .child(components::disabled_button(
                        "btn-wiz-finish-locked",
                        "Finish Setup",
                    ))
                    .into_any_element()
            } else if can_advance {
                components::primary_button("btn-wiz-finish", "Finish Setup")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, WizardAction::UnlockApp(false), cx);
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                components::disabled_button("btn-wiz-finish-locked", "Finish Setup")
                    .into_any_element()
            }
        }
        _ => {
            if can_advance {
                components::primary_button("btn-wiz-next", "Continue →")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        on_action(this, WizardAction::GoStep(step + 1), cx);
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                components::disabled_button("btn-wiz-next-locked", "Continue →").into_any_element()
            }
        }
    };

    let status_note = if state.busy {
        format!(
            "Operation in progress ({}) — navigation locked",
            format_elapsed(state.elapsed_secs())
        )
    } else if !lock_reason.is_empty() {
        lock_reason.to_string()
    } else {
        String::new()
    };

    let footer = div()
        .w_full()
        .px_6()
        .py_3()
        .bg(theme::bg_surface())
        .border_t_1()
        .border_color(theme::border_subtle())
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(back_control)
                .when(!status_note.is_empty(), |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(if state.busy {
                                theme::accent_cyan()
                            } else {
                                theme::status_warn()
                            })
                            .child(status_note),
                    )
                }),
        )
        .child(forward_control);

    div()
        .size_full()
        .bg(theme::bg_canvas())
        .text_color(theme::text_primary())
        .flex()
        .flex_col()
        .child(header)
        .child(
            div()
                .id("wiz-scroll")
                .flex_1()
                .min_h_0()
                .px_6()
                .py_4()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .items_center()
                .child(div().w_full().max_w(px(940.0)).child(step_body)),
        )
        .child(footer)
}

fn render_step1_system<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    let rig = &state.rig;
    div().flex().flex_col().gap_3().child(
        components::neon_card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Hardware & System Check"),
                    )
                    .child(if state.busy {
                        components::disabled_button("btn-wiz-rescan-locked", "Re-scan...")
                            .into_any_element()
                    } else {
                        components::secondary_button("btn-wiz-rescan", "Re-scan Hardware")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::RefreshDoctor, cx);
                                cx.notify();
                            }))
                            .into_any_element()
                    }),
            )
            .child(components::two_col_row(
                components::status_badge_row(
                    "Graphics Processor",
                    &format!(
                        "{} (VRAM: {} MB | Compute {})",
                        rig.cuda_uma.gpu_name, rig.cuda_uma.vram_mb, rig.cuda_uma.compute_cap
                    ),
                    rig.cuda_uma.cuda_driver_present,
                ),
                components::status_badge_row(
                    "System Memory & OS",
                    &format!(
                        "RAM: {} MB free | Commit: {} MB free | Build {}",
                        rig.avail_phys_mb, rig.avail_commit_mb, rig.windows_build
                    ),
                    rig.avail_phys_mb >= 4096,
                ),
            ))
            .child(components::two_col_row(
                components::status_badge_row(
                    "Git Toolchain",
                    if rig.git_ok {
                        "Available on PATH — mirror & patch sync ready"
                    } else {
                        "Git not found on PATH"
                    },
                    rig.git_ok,
                ),
                components::status_badge_row(
                    "Cargo / Rust Toolchain",
                    if rig.cargo_ok {
                        "Detected — local source builds supported"
                    } else {
                        "Optional (auto-installed for local builds)"
                    },
                    rig.cargo_ok,
                ),
            ))
            .child(components::two_col_row(
                components::status_badge_row(
                    "Runtime Environment",
                    "User-space execution (no system GDK needed)",
                    true,
                ),
                components::status_badge_row(
                    "Storage Policy",
                    "Independent Game Folder vs SSD Cache root",
                    true,
                ),
            )),
    )
}

fn render_step2_folders<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    let busy = state.busy;
    let pkg_valid = state.pkg_validation.as_ref().is_some_and(|v| v.is_valid);
    let pkg_detail = state
        .lockfile
        .package_dir
        .as_ref()
        .map(|p| {
            format!(
                "{} ({} | {} DLLs)",
                components::compact_text(&p.display().to_string(), 38),
                if state.lockfile.package_exe_name.is_empty() {
                    "missing".to_string()
                } else {
                    state.lockfile.package_exe_name.clone()
                },
                state
                    .pkg_validation
                    .as_ref()
                    .map(|v| v.dll_count)
                    .unwrap_or(0)
            )
        })
        .unwrap_or_else(|| "Select your game installation directory".into());

    let rt_root = state.lockfile.runtime_root();
    let darner_home = resolve_darner_home(&state.lockfile);

    div().flex().flex_col().gap_3().child(
        components::card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Game Folder & Independent Cache Workspace"),
                    )
                    .child(components::pill(
                        if pkg_valid { "READY" } else { "REQUIRED" },
                        if pkg_valid {
                            theme::status_ok()
                        } else {
                            theme::status_warn()
                        },
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child("Defaults place caches inside <game>\\fitlixo-cache automatically. You may relocate the unified Cache/Build Root (e.g. fast SSD Z:\\) or customize individual folders independently."),
            )
            .child(components::two_col_row(
                div()
                    .w_full()
                    .min_w_0()
                    .p_2p5()
                    .rounded_lg()
                    .bg(theme::bg_surface())
                    .border_1()
                    .border_color(if pkg_valid {
                        theme::status_ok()
                    } else {
                        theme::border_neon()
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::text_primary())
                                    .child("Target Game Folder"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(pkg_detail),
                            ),
                    )
                    .child(
                        components::primary_button("wiz-pick-pkg", "Game Dir...")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(
                                    this,
                                    WizardAction::PickFolder(FolderTarget::PackageDir),
                                    cx,
                                );
                                cx.notify();
                            })),
                    ),
                div()
                    .w_full()
                    .min_w_0()
                    .p_2p5()
                    .rounded_lg()
                    .bg(theme::bg_surface())
                    .border_1()
                    .border_color(theme::border_cyan())
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::text_primary())
                                    .child("Unified Cache & Build Root (SSD)"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(components::compact_text(
                                        &rt_root.display().to_string(),
                                        38,
                                    )),
                            ),
                    )
                    .child(
                        components::secondary_button("wiz-pick-cache", "Cache Drive...")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(
                                    this,
                                    WizardAction::PickFolder(FolderTarget::CacheRoot),
                                    cx,
                                );
                                cx.notify();
                            })),
                    ),
            ))
            .child(components::two_col_row(
                editable_path_row(
                    "wiz-pick-bin",
                    "Runtime Engine & Agility",
                    &state.lockfile.darner.darner_dir.display().to_string(),
                    true,
                    busy,
                    FolderTarget::DarnerDir,
                    cx,
                    on_action,
                ),
                editable_path_row(
                    "wiz-pick-home",
                    "Game Shader Cache & SDKs",
                    &darner_home.display().to_string(),
                    true,
                    busy,
                    FolderTarget::DarnerHome,
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                editable_path_row(
                    "wiz-pick-data",
                    "Saves & Indexed Cache Vault",
                    &state.lockfile.data_dir.display().to_string(),
                    true,
                    busy,
                    FolderTarget::DataDir,
                    cx,
                    on_action,
                ),
                editable_path_row(
                    "wiz-pick-build",
                    "Local Build & Temp Cache",
                    &state.lockfile.build_cache_dir.display().to_string(),
                    true,
                    busy,
                    FolderTarget::BuildCacheDir,
                    cx,
                    on_action,
                ),
            )),
    )
}

fn render_step3_repos<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    let darner_ok = !matches!(state.darner_repo_probe, Some(Err(_)));
    let darner_probe = match &state.darner_repo_probe {
        Some(Ok(h)) => format!("Boot Chain & Digest Verified ({h})"),
        Some(Err(e)) => format!("Verification failed: {e}"),
        None => "Self-contained AES-256-GCM + RSA-2048-OAEP runtime vault ready".to_string(),
    };
    let xmem_probe = match &state.xmem_repo_probe {
        Some(Ok(h)) => format!("Encrypted Bridge Vault Verified ({h})"),
        Some(Err(e)) => format!("Verification failed: {e}"),
        None => "Unified encrypted memory & bridge vault ready".to_string(),
    };

    div().w_full().min_w_0().flex().flex_col().gap_3().child(
        components::card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::text_primary())
                                    .child(if state.ui_lang == crate::i18n::UiLang::PtBr {
                                        "Integridade da Cadeia de Confiança e Cofres Criptografados"
                                    } else {
                                        "Boot Chain of Trust & Encrypted Runtime Vaults"
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(if state.ui_lang == crate::i18n::UiLang::PtBr {
                                        "Todos os pacotes de runtime e patches são validados internamente contra a chave mestra — sem dependência de repositórios externos."
                                    } else {
                                        "All runtime components and patches are verified cryptographically against your embedded root key — zero external upstream repositories needed."
                                    }),
                            ),
                    )
                    .child(components::pill(
                        if state.darner_repo_probe.as_ref().is_some_and(|r| r.is_ok()) {
                            "CHAIN VERIFIED"
                        } else if darner_ok {
                            "SEALED & READY"
                        } else {
                            "FAILED"
                        },
                        if darner_ok {
                            theme::status_ok()
                        } else {
                            theme::status_err()
                        },
                    )),
            )
            .child(components::status_badge_row(
                "Primary Integrated Runtime Vault (darner_source.flx + Boot Chain)",
                &darner_probe,
                darner_ok,
            ))
            .child(components::status_badge_row(
                "Cross-Platform Memory Bridge Vault (xmem_source.flx)",
                &xmem_probe,
                !matches!(state.xmem_repo_probe, Some(Err(_))),
            ))
            .child(components::status_badge_row(
                "Signed Release & String Vault Integrity",
                "certs/fitlixo-master.json -> certs/keychain.json -> assets/strings_vault.bin",
                true,
            ))
            .child(components::card().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Runtime Artifact Source"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(if state.ui_lang == crate::i18n::UiLang::PtBr {
                                "De onde o launcher pega o runtime patched: o release remoto do GitHub OU o bundle local da sua build."
                            } else {
                                "Where the launcher gets the patched runtime from: the remote GitHub release OR your local build bundle."
                            }),
                    )
                    .child(components::two_col_row(
                        components::radio_card(
                            "wiz-artifact-remote",
                            "Remote Release",
                            "Download from GitHub Releases (the CI/CD pipeline)",
                            state.runtime_artifact_source != crate::i18n::ArtifactSourceUi::Local,
                            cx,
                            move |this, cx| {
                                on_action(this, WizardAction::SetArtifactSource(crate::i18n::ArtifactSourceUi::Remote), cx);
                            },
                        ),
                        components::radio_card(
                            "wiz-artifact-local",
                            "Local Build Bundle",
                            "Use the local dist/darner-patched.flx (your local release build)",
                            state.runtime_artifact_source == crate::i18n::ArtifactSourceUi::Local,
                            cx,
                            move |this, cx| {
                                on_action(this, WizardAction::SetArtifactSource(crate::i18n::ArtifactSourceUi::Local), cx);
                            },
                        ),
                    )),
            )),
    )
}

fn render_step4_config<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    let page = state.wizard_config_page.clamp(0, 6);
    let page_opts = vec![
        ("Runtime".to_string(), 0u8),
        ("Picture".to_string(), 1u8),
        ("Upscaling & RT".to_string(), 2u8),
        ("Lighting".to_string(), 3u8),
        ("Memory".to_string(), 4u8),
        ("Frame Gen".to_string(), 5u8),
        ("HUD & Input".to_string(), 6u8),
    ];

    let preset_opts = vec![
        ("Custom".to_string(), sv(sid::PRESET_CUSTOM).to_string()),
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
    let cur_preset = state.f1_settings.get("DARNER_MENU_PRESET").to_string();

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

    let subpage_content = match page {
        0 => div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(components::two_col_row(
                components::radio_card(
                    "wiz-acq-prebuilt",
                    "Patched Release Artifact (Recommended)",
                    "Signed precompiled build — no Rust install needed",
                    !state.wizard_build_from_source,
                    cx,
                    move |this, cx| {
                        on_action(
                            this,
                            WizardAction::SelectRuntime(RuntimeBackend::Darner),
                            cx,
                        );
                        on_action(this, WizardAction::SetSourceBuild(false), cx);
                    },
                ),
                components::radio_card(
                    "wiz-acq-local",
                    "Compile Locally from Patched Source",
                    "Clone + apply patches + Cargo build (auto-installs Rust)",
                    state.wizard_build_from_source,
                    cx,
                    move |this, cx| {
                        on_action(
                            this,
                            WizardAction::SelectRuntime(RuntimeBackend::Darner),
                            cx,
                        );
                        on_action(this, WizardAction::SetSourceBuild(true), cx);
                    },
                ),
            ))
            .child(wiz_segmented(
                state,
                "DARNER_MENU_CONSOLE",
                "Console Hardware Target Profile",
                console_opts,
                cx,
                on_action,
            ))
            .child(wiz_segmented(
                state,
                "DARNER_PROMPTS",
                "Controller Glyph Icons",
                opts_plain(&[("Auto", "auto"), ("ABXY", "xbox"), ("Symbolic", "ps")]),
                cx,
                on_action,
            )),
        1 => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(wiz_segmented(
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
            .child(wiz_segmented(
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
            .child(wiz_segmented(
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
            .child(wiz_switch(
                state,
                "DARNER_FULLSCREEN",
                "Borderless Fullscreen",
                "Match monitor native resolution without window chrome",
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_HDR",
                "HDR Wide-Color Output",
                "Request 10-bit swapchain on HDR-capable displays",
                cx,
                on_action,
            )),
        2 => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(wiz_segmented(
                state,
                "DARNER_MENU_DLSS",
                sv(sid::CFG_UPSCALER_MODE),
                dlss_opts,
                cx,
                on_action,
            ))
            .child(wiz_segmented(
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
            .child(wiz_switch(
                state,
                "DARNER_HW_RT",
                "Hardware Ray Tracing",
                "Enable hardware acceleration structures where GPU supports DXR",
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_BVH_BUILDER",
                "GPU BVH Builder",
                "Build ray-tracing acceleration structures asynchronously on GPU",
                cx,
                on_action,
            )),
        3 => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(wiz_segmented(
                state,
                "DARNER_AMBIENT",
                "Ambient Light Estimate",
                opts_plain(&[("0.8", "0.8"), ("1.0", "1"), ("0.5", "0.5"), ("Off", "off")]),
                cx,
                on_action,
            ))
            .child(wiz_segmented(
                state,
                "DARNER_SHADOW_LIFT",
                "Shadow Tone Floor",
                opts_plain(&[
                    ("0", "0"),
                    ("0.06", "0.06"),
                    ("0.12", "0.12"),
                    ("0.21", "0.21"),
                    ("0.30", "0.3"),
                ]),
                cx,
                on_action,
            ))
            .child(wiz_segmented(
                state,
                "DARNER_AMBIENT_AIR",
                "Atmospheric Fog Cap",
                opts_plain(&[
                    ("0.5", "0.5"),
                    ("0.75", "0.75"),
                    ("1.0", "1"),
                    ("1.5", "1.5"),
                    ("None", "none"),
                ]),
                cx,
                on_action,
            ))
            .child(components::two_col_row(
                wiz_switch(
                    state,
                    "DARNER_PROBE_NEUTRAL",
                    "Neutral Probe Lighting",
                    "Clamp indirect bounce tint",
                    cx,
                    on_action,
                ),
                wiz_switch(
                    state,
                    "DARNER_AMBIENT_SPECULAR",
                    "Specular Reflect Estimate",
                    "Estimate secondary reflections",
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                wiz_switch(
                    state,
                    "DARNER_WATER_LIGHT",
                    "Water Lighting Passes",
                    "Enable water surface bounce shading",
                    cx,
                    on_action,
                ),
                wiz_switch(
                    state,
                    "DARNER_LEAVE_OUT",
                    "Skip Heavy Post Passes",
                    "Bypass costly fullscreen distortion",
                    cx,
                    on_action,
                ),
            )),
        4 => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(wiz_segmented(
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
            .child(wiz_segmented(
                state,
                "DARNER_PAINTED_EVERY",
                "Texture Re-Paint Interval",
                opts_plain(&[("Off", "off"), ("Every 4", "4"), ("Every 1", "1")]),
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_SOFT_VIEWS",
                "Non-Blocking Descriptor Views",
                "Reduce camera-cut frame hitches",
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_TEXTURE_NO_WAIT",
                "Asynchronous Texture Staging",
                "Avoid command queue stalls during background texture uploads",
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_WC_NO_BACK",
                "Skip Large CPU Readbacks",
                "Keep staging pools GPU-resident",
                cx,
                on_action,
            )),
        5 => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(wiz_segmented(
                state,
                "DARNER_MENU_FRAMEGEN",
                "Frame Multiplier",
                opts_plain(&[
                    ("Off", "off"),
                    ("2x", "2"),
                    ("3x", "3"),
                    ("4x", "4"),
                    ("5x", "5"),
                    ("6x", "6"),
                ]),
                cx,
                on_action,
            ))
            .child(wiz_segmented(
                state,
                "DARNER_MENU_FG_TYPE",
                "Frame Gen Backend",
                opts_plain(&[
                    ("Auto", "auto"),
                    ("DLSS", "dlss"),
                    ("FSR 3", "fsr3"),
                    ("FSR 4", "fsr4"),
                ]),
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_MOVIE_GATE",
                "Pause During Cutscenes",
                "Temporarily bypass interpolation in pre-rendered video",
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_MFG_UNLOCKER",
                "Multi-Frame Mod (RTX 20/30)",
                "Load installed frame-generation mod before device init",
                cx,
                on_action,
            ))
            .child(wiz_switch(
                state,
                "DARNER_FORCE_MFG_RTX40",
                "Force 3x Multiplier (RTX 40)",
                "Override native hardware cap when mod is enabled",
                cx,
                on_action,
            )),
        _ => div()
            .flex()
            .flex_col()
            .gap_2()
            .child(wiz_segmented(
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
            .child(wiz_segmented(
                state,
                "DARNER_PANEL_SEE",
                "In-Game F3 Panel Fade",
                opts_plain(&[("Solid", "0"), ("25%", "25"), ("50%", "50"), ("75%", "75")]),
                cx,
                on_action,
            ))
            .child(components::two_col_row(
                wiz_switch(
                    state,
                    "DARNER_NATIVE_MOUSE",
                    "Raw 1:1 Mouse Input",
                    "Direct hardware aim without curve",
                    cx,
                    on_action,
                ),
                wiz_switch(
                    state,
                    "DARNER_MENU_MOUSE",
                    "Cursor in Menus & Map",
                    "Allow pointer in UI overlays",
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                wiz_switch(
                    state,
                    "DARNER_FPS_LINE",
                    "Top FPS Banner",
                    "Show compact FPS line in-game",
                    cx,
                    on_action,
                ),
                wiz_switch(
                    state,
                    "DARNER_PANEL",
                    "Start With F3 Stats Open",
                    "Show extended GPU/CPU telemetry",
                    cx,
                    on_action,
                ),
            ))
            .child(components::two_col_row(
                wiz_switch(
                    state,
                    "DARNER_ADVISOR",
                    "Bottleneck Advisor",
                    "Display CPU/GPU limiter indicator",
                    cx,
                    on_action,
                ),
                wiz_switch(
                    state,
                    "DARNER_PANEL_GRAPHS",
                    "Frametime History Graphs",
                    "Render rolling latency charts",
                    cx,
                    on_action,
                ),
            )),
    };

    div()
        .flex()
        .flex_col()
        .gap_2p5()
        .child(
            components::neon_card().child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1p5()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::accent_cyan())
                            .child("OVERALL GRAPHICS QUALITY PRESET"),
                    )
                    .child(components::segmented_selector(
                        "wiz-f1-preset",
                        &preset_opts,
                        &cur_preset,
                        cx,
                        move |this, val, cx| {
                            on_action(
                                this,
                                WizardAction::ApplyPreset(F1Preset::from_str_loose(&val)),
                                cx,
                            );
                        },
                    )),
            ),
        )
        .child(
            components::card()
                .child(div().flex().items_center().justify_center().child(
                    components::segmented_selector(
                        "wiz-cfg-page",
                        &page_opts,
                        &page,
                        cx,
                        move |this, p, cx| {
                            on_action(this, WizardAction::SetConfigPage(p), cx);
                        },
                    ),
                ))
                .child(subpage_content),
        )
}

fn render_step5_deps<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    let busy = state.busy;
    let d = &state.deps_status;
    let progress = state.install_progress.as_ref();
    let yn = |b: bool| if b { "yes" } else { "no" };
    let ratio = if busy {
        progress.map(|p| p.ratio).unwrap_or(0.05)
    } else if d.core_ready_for_darner() {
        1.0
    } else {
        0.0
    };

    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            components::card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Runtime & SDK Dependencies"),
                        )
                        .child(components::pill(
                            if busy {
                                "INSTALLING"
                            } else if d.core_ready_for_darner() {
                                "ALL CORE READY"
                            } else {
                                "SETUP REQUIRED"
                            },
                            if busy {
                                theme::accent_cyan()
                            } else if d.core_ready_for_darner() {
                                theme::status_ok()
                            } else {
                                theme::status_warn()
                            },
                        )),
                )
                .child(components::two_col_row(
                    components::status_badge_row(
                        "Patched Runtime Binary",
                        &state.lockfile.darner.darner_dir.display().to_string(),
                        d.darner_exe,
                    ),
                    components::status_badge_row(
                        "Direct3D 12 Agility SDK 1.614.1",
                        "SHA-256 + Microsoft signature verified",
                        d.agility_d3d12,
                    ),
                ))
                .child(components::two_col_row(
                    components::status_badge_row(
                        "NVIDIA Streamline SDK 2.14.16",
                        &format!(
                            "{}/8 verified runtime libraries",
                            d.streamline_present_count
                        ),
                        d.streamline_dlss,
                    ),
                    components::status_badge_row(
                        "AMD FidelityFX FSR 3 SDK 2.4.0",
                        "Loader & frame generation DLLs verified",
                        d.amd_fsr3,
                    ),
                ))
                .child(components::switch_control(
                    "wiz-mfg-switch",
                    "Install Multi-Frame Mod (Optional)",
                    "Enables frame generation support on RTX 20 and 30 series GPUs",
                    state.wizard_include_mfg,
                    cx,
                    move |this, cx| {
                        if !busy {
                            on_action(this, WizardAction::ToggleMfgUnlocker, cx);
                        }
                    },
                ))
                .when(busy || progress.is_some(), |this| {
                    let stage_label = progress
                        .map(|p| format!("[{}/{}] {}", p.stage_idx, p.stage_total, p.stage_label))
                        .unwrap_or_else(|| "Running provisioning task...".to_string());
                    let detail = progress.map(|p| p.detail.clone()).unwrap_or_default();
                    this.child(
                        div()
                            .p_2p5()
                            .rounded_lg()
                            .bg(theme::bg_surface())
                            .border_1()
                            .border_color(theme::border_cyan())
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(theme::text_primary())
                                            .child(stage_label),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::accent_cyan())
                                            .child(format_elapsed(state.elapsed_secs())),
                                    ),
                            )
                            .child(components::progress_bar(ratio))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::text_muted())
                                    .child(components::compact_text(&detail, 88)),
                            ),
                    )
                }),
        )
        .child(
            components::card()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::text_primary())
                                .child("Pre-processing Pipeline (Co-processor)"),
                        )
                        .child(components::pill(
                            if state.toolset_status.missing_for_full_pipeline.is_empty() {
                                "FULL HARDWARE PIPELINE"
                            } else {
                                "PARTIAL (CPU FALLBACK)"
                            },
                            if state.toolset_status.missing_for_full_pipeline.is_empty() {
                                theme::status_ok()
                            } else {
                                theme::status_warn()
                            },
                        )),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(format!(
                            "CUDA toolkit: {} | NVENC: {} | AV1 decode: {} | BCPack (CUDA): {} | GPUs: {}",
                            yn(state.hardware_caps.cuda_toolkit),
                            yn(state.hardware_caps.nvenc_available),
                            yn(state.hardware_caps.av1_decode_available),
                            yn(state.hardware_caps.bcpack_cuda),
                            state.hardware_caps.gpus.len(),
                        )),
                )
                .children(state.toolset_status.missing_for_full_pipeline.iter().map(|m| {
                    div()
                        .text_xs()
                        .text_color(theme::status_warn())
                        .child(components::compact_text(&format!("missing: {m}"), 110))
                }))
                .children(state.pipeline_plan.iter().map(|plan| {
                    div()
                        .text_xs()
                        .text_color(theme::accent_cyan())
                        .child(format!(
                            "primary=#{} preprocess=#{} dedicated={} extra={}",
                            plan.primary_device,
                            plan.preprocess_device,
                            plan.has_dedicated_preprocess,
                            plan.extra_device
                                .map(|d| d.to_string())
                                .unwrap_or_else(|| "-".to_string()),
                        ))
                })),
        )
        .child(
            components::card()
                .child(
                    div()
                        .text_xs()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(theme::accent_cyan())
                        .child("Installer Output"),
                )
                .children(state.logs.iter().rev().take(6).rev().map(|line| {
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(components::compact_text(line, 110))
                })),
        )
}

fn render_step6_shaders<T: 'static>(
    state: &AppState,
    cx: &mut Context<T>,
    on_action: impl Fn(&mut T, WizardAction, &mut Context<T>) + Copy + 'static,
) -> gpui::Div {
    let busy = state.busy;
    let prog = &state.shader_progress;
    let ratio = prog
        .as_ref()
        .map(|p| p.done as f32 / p.total.max(1) as f32)
        .unwrap_or(if state.boot_certified { 1.0 } else { 0.0 });
    let ready = state.boot_certified || state.shader_report.as_ref().is_some_and(|r| r.is_ok());

    div().flex().flex_col().gap_3().child(
        components::neon_card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme::text_primary())
                            .child("Shader Cache & Pipeline Preparation"),
                    )
                    .child(components::pill(
                        if busy {
                            "PREPARING"
                        } else if ready {
                            "READY"
                        } else {
                            "REQUIRED"
                        },
                        if busy {
                            theme::accent_cyan()
                        } else if ready {
                            theme::status_ok()
                        } else {
                            theme::status_warn()
                        },
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child("Indexes DirectX containers and compiles required host pipelines into your selected Cache Home outside any source tree."),
            )
            .child(components::switch_control(
                "wiz-preload-switch",
                "Compile Host Shader Pipelines (Darner Preload)",
                "Runs full runtime translation & pipeline warmup into your isolated Cache Home",
                state.wizard_run_darner_preload,
                cx,
                move |this, cx| {
                    if !busy {
                        on_action(this, WizardAction::ToggleDarnerPreload, cx);
                    }
                },
            ))
            .child(components::progress_bar(ratio))
            .child(
                div()
                    .text_xs()
                    .text_color(if matches!(state.shader_report, Some(Err(_))) {
                        theme::status_err()
                    } else {
                        theme::accent_cyan()
                    })
                    .child(if let Some(p) = prog {
                        format!(
                            "{} — {}/{} ({}s)",
                            p.phase,
                            p.done,
                            p.total,
                            state.elapsed_secs().max(p.elapsed_ms / 1000)
                        )
                    } else if let Some(Ok(rep)) = &state.shader_report {
                        format!(
                            "Completed in {} ms — {} files scanned, {} indexed entries, {} workers",
                            rep.elapsed_ms,
                            rep.artifacts_scanned,
                            rep.total_vault_entries,
                            rep.recommended_workers
                        )
                    } else if let Some(Err(e)) = &state.shader_report {
                        format!("Preparation stopped: {}", components::compact_text(e, 110))
                    } else if state.boot_certified {
                        "Fast Boot Lock verified cleanly for current runtime and package."
                            .to_string()
                    } else {
                        "Click Prepare Shader Cache below to translate & warm pipelines."
                            .to_string()
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(if busy {
                        components::disabled_button("btn-wiz-shaders-locked", "Preparing Cache...")
                            .into_any_element()
                    } else {
                        components::primary_button("btn-wiz-shaders", "Prepare Shader Cache")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::RunFastShaders, cx);
                                cx.notify();
                            }))
                            .into_any_element()
                    })
                    .when(busy, |this| {
                        this.child(
                            components::danger_button("btn-wiz-shaders-cancel", "Cancel")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    on_action(this, WizardAction::CancelOperation, cx);
                                    cx.notify();
                                })),
                        )
                    })
                    .child(if ready && !busy {
                        components::secondary_button("btn-wiz-launch", "Save & Launch Game")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                on_action(this, WizardAction::UnlockApp(true), cx);
                                cx.notify();
                            }))
                            .into_any_element()
                    } else {
                        components::disabled_button("btn-wiz-launch-locked", "Save & Launch Game")
                            .into_any_element()
                    }),
            ),
    )
    .child(
        components::card()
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
                            .child("Live Shader Pipeline Output"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(if busy {
                                format!("Elapsed {}", format_elapsed(state.elapsed_secs()))
                            } else {
                                "Also streamed to terminal stdout".to_string()
                            }),
                    ),
            )
            .children(state.logs.iter().rev().take(8).rev().map(|line| {
                div()
                    .text_xs()
                    .text_color(theme::text_muted())
                    .child(components::compact_text(line, 112))
            })),
    )
}
