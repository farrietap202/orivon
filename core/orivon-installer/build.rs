// The desktop build only produces WebView2Loader.dll with the GNU toolchain. With MSVC (local
// Build Tools and the windows-latest CI runner) the WebView2 loader is linked statically into
// orivon-desktop.exe, so the DLL is optional: embed it when present, otherwise embed nothing.
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dll = manifest.join("../../apps/desktop/src-tauri/target/release/WebView2Loader.dll");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("WebView2Loader.dll");
    println!("cargo:rerun-if-changed={}", dll.display());
    if dll.exists() {
        std::fs::copy(&dll, &out).expect("copy WebView2Loader.dll");
    } else {
        std::fs::write(&out, []).expect("write empty WebView2Loader placeholder");
    }
}
