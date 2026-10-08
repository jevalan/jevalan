use std::process::Command;

fn jevalon(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_jevalon")).args(args).env_remove("JEVALON_FX").output().unwrap()
}

#[test]
fn tui_help_lists_the_live_source_options() {
    let out = jevalon(&["tui", "--help"]);
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("--url") && help.contains("--token"), "{help}");
}

#[test]
fn tui_help_hides_the_token_value() {
    let out = Command::new(env!("CARGO_BIN_EXE_jevalon"))
        .args(["tui", "--help"])
        .env("JEVALON_TOKEN", "supersecret123")
        .output()
        .unwrap();
    let all = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(!all.contains("supersecret123"), "{all}");
}

#[test]
fn unknown_fx_mode_is_rejected() {
    let out = jevalon(&["tui", "--fake", "--fx", "loud"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("fx desconocido"));
}

#[test]
fn serve_with_bad_config_exits_2() {
    let path = std::env::temp_dir().join(format!("jevalon-cli-{}.yaml", std::process::id()));
    std::fs::write(
        &path,
        "default_backend: inexistente
",
    )
    .unwrap();
    let out = jevalon(&["serve", "--config", path.to_str().unwrap()]);
    let _ = std::fs::remove_file(&path);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("inexistente"));
}
