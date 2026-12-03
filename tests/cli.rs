use std::process::Command;

#[test]
fn version_reports_pdvim_without_loading_the_gui_or_configuration() {
    let output = Command::new(env!("CARGO_BIN_EXE_pdvim"))
        .args([
            "--config",
            "/nonexistent/pdvim-test/config.toml",
            "--version",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("pdvim {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(output.stderr.is_empty());
}
