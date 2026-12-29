fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os == "android" || std::env::var_os("CARGO_FEATURE_MIC").is_none() { return; }
    let voice = "../../native/voice";
    println!("cargo:rerun-if-changed={voice}/print.c");
    println!("cargo:rerun-if-changed={voice}/print.h");
    cc::Build::new().file(format!("{voice}/print.c")).opt_level(2).compile("openfall_voice");
}
