#![cfg(target_os = "windows")]

#[test]
#[ignore = "requires OPENFALL_E2E=1 and a dedicated desktop"]
fn type_click_and_cancel() {
    if std::env::var("OPENFALL_E2E").as_deref() != Ok("1") {
        return;
    }
    let status = std::process::Command::new("python")
        .args(["tests/fixtures/desktop.py", env!("CARGO_BIN_EXE_openfall")])
        .status()
        .unwrap();
    assert!(status.success());
}
