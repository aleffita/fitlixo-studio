use std::process::Command;

use fitlixo_core::adapters::OsCommandExecutor;
use fitlixo_core::domain::f1_settings::{F1Preset, F1Settings};
use fitlixo_core::domain::string_vault::{sid, sv};
use fitlixo_core::services::{git_service, saves_manager, updater_service};

#[test]
fn contract_git_clone_fetch_rebase_and_conflict_abort() {
    let base = std::env::temp_dir().join(format!("fitlixo-git-contract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let bare = base.join("upstream.git");
    let seed = base.join("seed");
    let client = base.join("client");

    assert!(
        Command::new("git")
            .args(["init", "--bare", "-b", "main"])
            .arg(&bare)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("git")
            .arg("clone")
            .arg(&bare)
            .arg(&seed)
            .status()
            .unwrap()
            .success()
    );
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["config", "user.name", "Test"])
        .status();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["config", "user.email", "test@local"])
        .status();
    std::fs::write(seed.join("README.md"), b"v1\n").unwrap();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["add", "."])
        .status();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["commit", "-m", "init"])
        .status();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["push", "-u", "origin", "main"])
        .status();

    let exec = OsCommandExecutor;
    git_service::clone_with_mirrors(&exec, &bare.display().to_string(), &[], &client).unwrap();

    // Advance upstream
    std::fs::write(seed.join("README.md"), b"v2\n").unwrap();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["commit", "-am", "v2"])
        .status();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["push"])
        .status();

    let status = git_service::fetch_and_compare(&exec, &client).unwrap();
    assert_eq!(status.commits_behind, 1);

    let msg = git_service::update_repo(&exec, &client, false).unwrap();
    assert!(msg.contains("Fast-forwarded"));

    // Create a conflict and verify rebase auto-aborts cleanly
    let _ = Command::new("git")
        .arg("-C")
        .arg(&client)
        .args(["config", "user.name", "Client"])
        .status();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&client)
        .args(["config", "user.email", "c@local"])
        .status();
    std::fs::write(client.join("README.md"), b"client-conflict\n").unwrap();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&client)
        .args(["commit", "-am", "client"])
        .status();

    std::fs::write(seed.join("README.md"), b"upstream-conflict\n").unwrap();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["commit", "-am", "upstream"])
        .status();
    let _ = Command::new("git")
        .arg("-C")
        .arg(&seed)
        .args(["push"])
        .status();

    let err = git_service::update_repo(&exec, &client, true).unwrap_err();
    assert!(err.contains("aborted cleanly"));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn contract_saves_backup_and_non_destructive_migration() {
    let base = std::env::temp_dir().join(format!("fitlixo-saves-contract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let src = base.join("src_saves");
    let dst = base.join("dst_saves");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&dst).unwrap();
    std::fs::write(src.join("slot0.sav"), b"new-save").unwrap();
    std::fs::write(dst.join("slot0.sav"), b"old-save").unwrap();

    let backup = saves_manager::migrate_saves(&src, &dst).unwrap();
    assert!(backup.is_some());
    assert_eq!(std::fs::read(dst.join("slot0.sav")).unwrap(), b"new-save");
    assert_eq!(
        std::fs::read(backup.unwrap().join("slot0.sav")).unwrap(),
        b"old-save"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn contract_sha256_sums_verification_and_tamper_rejection() {
    let payload = b"fitlixo-signed-artifact";
    let hex = updater_service::sha256_bytes(payload);
    let sums = format!("{hex}  fitlixo-studio.exe\n");

    assert!(updater_service::verify_sha256_sums(&sums, "fitlixo-studio.exe", payload).is_ok());
    let tampered = b"fitlixo-signed-artifacT";
    assert!(updater_service::verify_sha256_sums(&sums, "fitlixo-studio.exe", tampered).is_err());
}

#[test]
fn contract_f1_settings_preset_persistence() {
    let base = std::env::temp_dir().join(format!("fitlixo-f1-contract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let file = base.join("darner-settings.txt");
    let mut s = F1Settings::default();
    s.apply_preset(F1Preset::High);
    s.save_to_file(&file).unwrap();
    let loaded = F1Settings::load_from_file(&file);
    assert_eq!(loaded.get("DARNER_MENU_CONSOLE"), sv(sid::CLI_CONSOLE_HIGH));
    assert_eq!(loaded.get("DARNER_MENU_RES"), "1080to1440");
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn contract_target_res_720_1080_and_embedded_blobs() {
    use fitlixo_core::domain::encrypted_blob::{
        DARNER_SOURCE_BLOB, EMBEDDED_PATCHES, XMEM_SOURCE_BLOB, decrypt_blob,
    };
    use fitlixo_core::domain::profile::{LaunchProfile, ScalingMode};

    let pkg_exe = std::path::Path::new("game.exe");
    let mut p720 = LaunchProfile::recommended_tier();
    p720.scaling_mode = ScalingMode::Fixed(720);
    let (args720, env720) = p720.build_darner_args(pkg_exe, false, None);
    assert!(args720.contains(&format!("--{}", sv(sid::CLI_CONSOLE_COMPACT))));
    // No home → no config variable: the resolution travels as the CLI arg and
    // the artifact (written at launch), never as a `DARNER_*` env knob.
    assert!(env720.is_empty());

    let mut p1080 = LaunchProfile::recommended_tier();
    p1080.scaling_mode = ScalingMode::Fixed(1080);
    let (args1080, env1080) = p1080.build_darner_args(pkg_exe, false, None);
    assert!(args1080.windows(2).any(|w| w == ["--res", "1080to1440"]));
    assert!(env1080.is_empty());

    let darner_zip = decrypt_blob(DARNER_SOURCE_BLOB).expect("Darner blob decrypts");
    assert_eq!(&darner_zip[..2], b"PK");
    let xmem_zip = decrypt_blob(XMEM_SOURCE_BLOB).expect("XMem blob decrypts");
    assert_eq!(&xmem_zip[..2], b"PK");
    // The embedded stack must match patches\ 1:1 (currently 0001-0012 plus
    // the 0013 pair and 0014; patch-gen folds 0014 into the 0013 pair).
    assert_eq!(EMBEDDED_PATCHES.len(), 15);
}
