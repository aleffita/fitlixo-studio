mod components;
mod coproc_cuda;
mod i18n;
mod overlay;
mod state;
mod theme;
mod views;

use std::time::Duration;

use fitlixo_core::domain::qr::livepix_qr_svg;
use fitlixo_core::domain::string_vault::{sid, sv};
use fitlixo_core::services::updater_service;
use gpui::{
    App, Application, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, WindowBounds, WindowOptions, div, prelude::*, px,
    size,
};

use crate::state::{AppState, NavSection};
use crate::views::config::ConfigAction;
use crate::views::dashboard::DashAction;
use crate::views::tools::ToolsAction;
use crate::views::updates::UpdatesAction;
use crate::views::wizard::WizardAction;

struct FitLixoStudioApp {
    state: AppState,
}

impl FitLixoStudioApp {
    fn new_with_launch_opts(
        override_tab: Option<NavSection>,
        force_wizard_step: Option<u8>,
        config_page: Option<u8>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let should_stop = this
                    .update(cx, |app, cx| {
                        if app.state.poll_events() || app.state.busy {
                            cx.notify();
                        }
                    })
                    .is_err();
                if should_stop {
                    break;
                }
            }
        })
        .detach();

        let mut state = AppState::new();
        if let Some(step) = force_wizard_step {
            state.wizard_active = true;
            state.wizard_step = step.clamp(1, 6);
            if let Some(p) = config_page {
                state.wizard_config_page = p.clamp(0, 6);
            }
        } else if let Some(tab) = override_tab {
            state.wizard_active = false;
            state.active_tab = tab;
            if let Some(p) = config_page {
                state.config_picture_page = p.clamp(0, 1);
            }
        }
        Self { state }
    }

    fn handle_wizard(&mut self, action: WizardAction, _cx: &mut Context<Self>) {
        match action {
            WizardAction::GoStep(s) => {
                if !self.state.busy {
                    self.state.wizard_step = s.clamp(1, 6);
                }
            }
            WizardAction::SetConfigPage(p) => {
                self.state.wizard_config_page = p.clamp(0, 6);
            }
            WizardAction::SetF1(key, value) => {
                if matches!(
                    key,
                    "DARNER_MENU_CONSOLE"
                        | "DARNER_MENU_RES"
                        | "DARNER_MENU_S_RES"
                        | "DARNER_MENU_DLSS"
                        | "DARNER_DLSS_PRESET"
                        | "DARNER_HW_RT"
                        | "DARNER_BVH_BUILDER"
                        | "DARNER_AMBIENT"
                        | "DARNER_SHADOW_LIFT"
                        | "DARNER_MENU_FRAMEGEN"
                ) {
                    self.state
                        .f1_settings
                        .set("DARNER_MENU_PRESET", sv(sid::PRESET_CUSTOM));
                }
                self.state.set_f1_value(key, &value);
            }
            WizardAction::RefreshDoctor => self.state.run_rig_doctor_async(),
            WizardAction::PickFolder(target) => {
                if !self.state.busy {
                    self.state.pick_folder_async(target);
                }
            }
            WizardAction::SelectRuntime(rt) => {
                let unified = match rt {
                    fitlixo_core::domain::lockfile::RuntimeBackend::SourceLayer => {
                        fitlixo_core::domain::lockfile::RuntimeBackend::Darner
                    }
                    other => other,
                };
                self.state.lockfile.active_runtime = unified;
                self.state.save_lock();
            }
            WizardAction::ApplyPreset(preset) => self.state.set_f1_preset(preset),
            WizardAction::SetSourceBuild(v) => {
                self.state.wizard_build_from_source = v;
            }
            WizardAction::SetArtifactSource(src) => {
                self.state.runtime_artifact_source = src;
            }
            WizardAction::ToggleMfgUnlocker => {
                self.state.wizard_include_mfg = !self.state.wizard_include_mfg;
            }
            WizardAction::ToggleDarnerPreload => {
                self.state.wizard_run_darner_preload = !self.state.wizard_run_darner_preload;
            }
            WizardAction::ProbeRepos => self.state.probe_upstream_repos_async(),
            WizardAction::ProvisionAll => self.state.provision_all_deps_async(),
            WizardAction::CancelOperation => self.state.cancel_active_operation(),
            WizardAction::RunFastShaders => self.state.run_shader_recompilation_async(),
            WizardAction::UnlockApp(launch) => {
                self.state.complete_onboarding_and_unlock(launch);
            }
        }
    }

    fn handle_dash(&mut self, action: DashAction) {
        match action {
            DashAction::Launch(dry_run) => self.state.launch_runtime(dry_run),
            DashAction::FastShadersAndCertify => {
                self.state.run_shader_recompilation_async();
                self.state.certify_smart_boot_now();
            }
            DashAction::OpenCompanionHud => self.state.launch_companion_hud(),
            DashAction::KillZombies => self.state.kill_zombies(),
        }
    }

    fn handle_config(&mut self, action: ConfigAction) {
        match action {
            ConfigAction::SwitchSubTab(tab) => self.state.config_subtab = tab,
            ConfigAction::SetPicturePage(page) => {
                self.state.config_picture_page = page.clamp(0, 1);
            }
            ConfigAction::ApplyPreset(preset) => self.state.set_f1_preset(preset),
            ConfigAction::SetF1(key, value) => self.state.set_f1_value(key, &value),
            ConfigAction::ResetF1 => self.state.reset_f1_settings(),
            ConfigAction::SelectProfile(key) => {
                self.state.lockfile.active_profile = key.clone();
                self.state.save_lock();
                self.state.push_log(format!("[*] Active profile: {key}"));
            }
            ConfigAction::ToggleFullscreen => {
                let key = self.state.lockfile.active_profile.clone();
                if let Some(p) = self.state.lockfile.profiles.get_mut(&key) {
                    p.fullscreen = !p.fullscreen;
                }
                self.state.save_lock();
            }
            ConfigAction::ToggleSmartBootLock => {
                self.state.lockfile.shader_accel.smart_boot_lock =
                    !self.state.lockfile.shader_accel.smart_boot_lock;
                self.state.save_lock();
            }
        }
    }

    fn handle_updates(&mut self, action: UpdatesAction) {
        match action {
            UpdatesAction::VerifyBootChain => self.state.probe_upstream_repos_async(),
            UpdatesAction::DownloadDarner => self.state.download_darner_async(),
            UpdatesAction::ProvisionAllSdks => self.state.provision_all_deps_async(),
            UpdatesAction::CheckStudioUpdate => self.state.check_studio_updates_async(),
        }
    }

    fn handle_tools(&mut self, action: ToolsAction) {
        match action {
            ToolsAction::BackupSaves => self.state.backup_saves_now(),
            ToolsAction::InspectLogs => self.state.inspect_latest_logs(),
            ToolsAction::PickFolder(target) => self.state.pick_folder_async(target),
            ToolsAction::RunSetupWizard => self.state.reopen_wizard(1),
        }
    }
}

impl Render for FitLixoStudioApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.state.wizard_active {
            return views::wizard::render_wizard(&self.state, cx, |this, action, cx| {
                Self::handle_wizard(this, action, cx);
            })
            .into_any_element();
        }

        let active = self.state.active_tab;

        let sidebar = div()
            .w(px(225.0))
            .h_full()
            .bg(theme::bg_surface())
            .border_r_1()
            .border_color(theme::border_subtle())
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .pb_3()
                            .mb_2()
                            .border_b_1()
                            .border_color(theme::border_subtle())
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(theme::accent_magenta())
                                    .child(sv(sid::APP_NAME)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::accent_cyan())
                                    .child(format!("fitlixo v{}", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(components::nav_tab(
                        "nav-dash",
                        crate::i18n::nav_label(self.state.ui_lang, "dashboard"),
                        active == NavSection::Dashboard,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Dashboard;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-cfg",
                        crate::i18n::nav_label(self.state.ui_lang, "config"),
                        active == NavSection::Config,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Config;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-upd",
                        crate::i18n::nav_label(self.state.ui_lang, "updates"),
                        active == NavSection::Updates,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Updates;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-autotune",
                        format!(
                            "{} [WIP]",
                            crate::i18n::nav_label(self.state.ui_lang, "autotune"),
                        ),
                        active == NavSection::AutoTune,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::AutoTune;
                            cx.notify();
                        },
                        cx,
                    ))
                    .child(components::nav_tab(
                        "nav-tools",
                        crate::i18n::nav_label(self.state.ui_lang, "tools"),
                        active == NavSection::Tools,
                        |this, _, _, cx| {
                            this.state.active_tab = NavSection::Tools;
                            cx.notify();
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(components::segmented_selector(
                        "sidebar-lang",
                        &[
                            ("EN".to_string(), crate::i18n::UiLang::En),
                            ("PT-BR".to_string(), crate::i18n::UiLang::PtBr),
                        ],
                        &self.state.ui_lang,
                        cx,
                        |this, lang, _| {
                            this.state.set_ui_lang(lang);
                        },
                    ))
                    .child(components::livepix_qr_card(96.0)),
            );

        let content_area = div()
            .id("main-scroll")
            .w_full()
            .min_w_0()
            .flex_1()
            .min_h_0()
            .p_5()
            .overflow_y_scroll()
            .child(match active {
                NavSection::Dashboard => {
                    views::dashboard::render_dashboard(&self.state, cx, Self::handle_dash)
                        .into_any_element()
                }
                NavSection::Config => {
                    views::config::render_config(&self.state, cx, Self::handle_config)
                        .into_any_element()
                }
                NavSection::Updates => {
                    views::updates::render_updates(&self.state, cx, Self::handle_updates)
                        .into_any_element()
                }
                NavSection::AutoTune => components::neon_card()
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
                                    .child(crate::i18n::nav_label(
                                        self.state.ui_lang,
                                        "autotune",
                                    )),
                            )
                            .child(components::pill(
                                crate::i18n::nav_label(self.state.ui_lang, "in_construction"),
                                theme::status_warn(),
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::text_muted())
                            .child(if self.state.ui_lang == crate::i18n::UiLang::PtBr {
                                "Benchmark integrado e calibração automática de GPU/VRAM planejados para uma versão futura."
                            } else {
                                "Integrated hardware benchmark and automatic configuration calibration planned for a future milestone."
                            }),
                    )
                    .into_any_element(),
                NavSection::Tools => {
                    views::tools::render_tools(&self.state, cx, Self::handle_tools)
                        .into_any_element()
                }
            });

        let latest_log = self
            .state
            .logs
            .last()
            .cloned()
            .unwrap_or_else(|| "Ready.".to_string());

        let console_drawer = if self.state.console_open {
            div()
                .h(px(140.0))
                .bg(theme::bg_surface())
                .border_t_1()
                .border_color(theme::border_neon())
                .p_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme::accent_cyan())
                                .child("LIVE CONSOLE"),
                        )
                        .child(
                            div()
                                .id("btn-hide-console")
                                .text_xs()
                                .text_color(theme::text_muted())
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.console_open = false;
                                    cx.notify();
                                }))
                                .child("Hide"),
                        ),
                )
                .child(
                    div()
                        .id("console-lines")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .children(self.state.logs.iter().rev().take(20).rev().map(|line| {
                            div()
                                .text_xs()
                                .text_color(theme::text_muted())
                                .child(line.clone())
                        })),
                )
                .into_any_element()
        } else {
            div()
                .h(px(28.0))
                .bg(theme::bg_surface())
                .border_t_1()
                .border_color(theme::border_subtle())
                .px_3()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_muted())
                        .child(latest_log),
                )
                .child(
                    div()
                        .id("btn-show-console")
                        .text_xs()
                        .text_color(theme::accent_cyan())
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.console_open = true;
                            cx.notify();
                        }))
                        .child("Show Live Console"),
                )
                .into_any_element()
        };

        div()
            .size_full()
            .bg(theme::bg_canvas())
            .text_color(theme::text_primary())
            .flex()
            .flex_row()
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .h_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(content_area)
                    .child(console_drawer),
            )
            .into_any_element()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("fitlixo-studio {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "fitlixo-studio {} - DirectX Runtime Launcher",
            env!("CARGO_PKG_VERSION")
        );
        println!(
            "Usage: fitlixo-studio.exe [--version | --help | --check-update | --seal-blob <in> <out> | --extract-blob <blob> <dest> | --rotate-keychain <tag> <cert_json> <keychain_json> | --wrap-blob-layer <blob> <cert_json> <keychain_json> | --verify-keychain <cert_json> <keychain_json> | --overlay | --wizard | --step <1..6> | --tab <dashboard|config|updates|tools> | --config-page <0..6> | --emit-qr-svg <path>]"
        );
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--rotate-keychain")
        && let (Some(tag), Some(cert_p), Some(chain_p)) =
            (args.get(pos + 1), args.get(pos + 2), args.get(pos + 3))
    {
        use fitlixo_core::domain::encrypted_blob::{EnvLane, KeyChainManifest, append_keychain_epoch};
        let cert_json = std::fs::read_to_string(cert_p).expect("Failed reading master cert JSON");
        let chain_path = std::path::Path::new(chain_p);
        let mut chain = KeyChainManifest::load_file(chain_path).expect("Failed loading keychain");
        // The release lane travels on the manifest (top-level, outside the
        // hash-chained epoch links): the launcher derives the artifact's lane
        // from this instead of a sidecar marker file.
        if let Some(channel) = args.get(pos + 4) {
            let lane = EnvLane::parse(channel)
                .ok_or_else(|| format!("unknown channel '{channel}' (dev|staging|prod)"))
                .expect("invalid --rotate-keychain channel");
            chain.channel = Some(lane.as_str().to_string());
        }
        let link = append_keychain_epoch(&mut chain, tag, &cert_json)
            .expect("Failed appending rotated keychain epoch");
        chain.save_file(chain_path).expect("Failed saving keychain");
        println!(
            "Rotated keychain to epoch {} for release {} (link {}, channel {})",
            link.epoch,
            link.release_tag,
            link.link_sha256,
            chain.env_lane().map_or("unset", |l| l.as_str())
        );
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--wrap-blob-layer")
        && let (Some(blob_p), Some(cert_p), Some(chain_p)) =
            (args.get(pos + 1), args.get(pos + 2), args.get(pos + 3))
    {
        use fitlixo_core::domain::encrypted_blob::{KeyChainManifest, add_key_layer_to_blob};
        let raw = std::fs::read(blob_p).expect("Failed reading blob");
        let cert_json = std::fs::read_to_string(cert_p).expect("Failed reading master cert JSON");
        let chain = KeyChainManifest::load_file(std::path::Path::new(chain_p))
            .expect("Failed loading keychain");
        let head = chain.head_epoch();
        let layered = add_key_layer_to_blob(&raw, head, &cert_json, &chain)
            .expect("Failed adding key-wrap layer");
        std::fs::write(blob_p, &layered).expect("Failed updating layered blob");
        println!("Added key-wrap layer (epoch {head}) to {blob_p} without re-encrypting payload");
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--verify-keychain")
        && let (Some(cert_p), Some(chain_p)) = (args.get(pos + 1), args.get(pos + 2))
    {
        use fitlixo_core::domain::encrypted_blob::{KeyChainManifest, derive_epoch_kek};
        let cert_json = std::fs::read_to_string(cert_p).expect("Failed reading master cert JSON");
        let chain = KeyChainManifest::load_file(std::path::Path::new(chain_p))
            .expect("Failed loading keychain");
        let head = chain.head_epoch();
        derive_epoch_kek(head, &cert_json, &chain).expect("Boot chain verification failed");
        println!("Verified Boot Chain of Trust from Root (epoch 0) through head epoch {head}");
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--seal-blob")
        && let (Some(in_path), Some(out_path)) = (args.get(pos + 1), args.get(pos + 2))
    {
        let raw = std::fs::read(in_path).expect("Failed reading input payload to seal");
        let sealed = fitlixo_core::domain::encrypted_blob::seal_blob_default(&raw)
            .expect("Failed sealing encrypted blob");
        if let Some(parent) = std::path::Path::new(out_path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(out_path, sealed).expect("Failed writing sealed .flx blob");
        println!("Sealed {} -> {} ({} bytes)", in_path, out_path, raw.len());
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--extract-blob")
        && let (Some(blob_path), Some(dest_dir)) = (args.get(pos + 1), args.get(pos + 2))
    {
        let blob = std::fs::read(blob_path).expect("Failed reading encrypted blob");
        if std::path::Path::new(blob_path)
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.contains("source"))
        {
            let count = fitlixo_core::domain::encrypted_blob::extract_encrypted_zip_to_dir(
                &blob,
                std::path::Path::new(dest_dir),
            )
            .expect("Failed extracting encrypted source archive");
            println!("Extracted {count} files from {blob_path} -> {dest_dir}");
        } else {
            let plain = fitlixo_core::domain::encrypted_blob::decrypt_blob(&blob)
                .expect("Failed decrypting .flx blob");
            let dest = std::path::Path::new(dest_dir);
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(dest, &plain).expect("Failed writing decrypted file");
            println!(
                "Decrypted {blob_path} -> {dest_dir} ({} bytes)",
                plain.len()
            );
        }
        return;
    }
    if args.iter().any(|a| a == "--check-update") {
        match updater_service::check_for_studio_update(env!("CARGO_PKG_VERSION")) {
            Ok(res) => println!(
                "current={} latest={} update_available={}",
                res.current_version, res.latest_version, res.update_available
            ),
            Err(e) => eprintln!("Update check failed: {e}"),
        }
        return;
    }
    if let Some(pos) = args.iter().position(|a| a == "--emit-qr-svg")
        && let Some(out_path) = args.get(pos + 1)
    {
        let svg = livepix_qr_svg();
        if let Some(parent) = std::path::Path::new(out_path).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(out_path, svg).expect("Failed to write QR SVG");
        println!("Wrote LivePix QR SVG to {out_path}");
        return;
    }
    if args.iter().any(|a| a == "--overlay") {
        Application::new().run(|cx: &mut App| {
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            overlay::open_overlay_window(cx);
        });
        return;
    }

    let force_wizard_step = if let Some(pos) = args.iter().position(|a| a == "--step") {
        args.get(pos + 1)
            .and_then(|s| s.parse::<u8>().ok())
            .or(Some(1))
    } else if args.iter().any(|a| a == "--wizard") {
        Some(1)
    } else {
        None
    };

    let override_tab = if let Some(pos) = args.iter().position(|a| a == "--tab") {
        match args.get(pos + 1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("config") => Some(NavSection::Config),
            Some("updates") => Some(NavSection::Updates),
            Some("autotune") => Some(NavSection::AutoTune),
            Some("tools") => Some(NavSection::Tools),
            _ => Some(NavSection::Dashboard),
        }
    } else {
        None
    };

    let config_page = args
        .iter()
        .position(|a| a == "--config-page")
        .and_then(|pos| args.get(pos + 1))
        .and_then(|s| s.parse::<u8>().ok());

    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1140.0), px(760.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some(sv(sid::WINDOW_TITLE).into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    FitLixoStudioApp::new_with_launch_opts(
                        override_tab,
                        force_wizard_step,
                        config_page,
                        cx,
                    )
                })
            },
        )
        .expect("Failed to open FitLixo Studio window");
    });
}
