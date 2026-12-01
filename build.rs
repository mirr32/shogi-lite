// Windows(MSVC)では、ボタンを今風の見た目にし高 DPI に対応するためのマニフェストを exe に埋め込む
fn main() {
    println!("cargo:rerun-if-changed=shogi-lite.exe.manifest");
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.ends_with("windows-msvc") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("shogi-lite.exe.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
    }
}
