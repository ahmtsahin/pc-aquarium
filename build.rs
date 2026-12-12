//! Uygulama bildirimini (manifest) çalıştırılabilir dosyanın içine gömer.
//!
//! Bildirim, Windows'a iki şey söyler: uygulama güncel Windows sürümleri için yazılmıştır
//! (duvar kâğıdı modundaki katmanlı çocuk pencere bunu ister) ve her ekranın kendi ölçeğini
//! bilir (yüksek çözünürlüklü ekranlarda bulanık görünmez).

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/sys/macos.m");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").map(|v| v == "msvc").unwrap_or(false);
    if msvc {
        let dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
        let manifest = std::path::Path::new(&dir).join("app.manifest");
        println!("cargo:rustc-link-arg-bin=pc-aquarium=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=pc-aquarium=/MANIFESTINPUT:{}", manifest.display());
    }
    #[cfg(target_os = "macos")]
    {
        let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
        if target_os == "macos" {
            cc::Build::new()
                .file("src/sys/macos.m")
                .flag("-fobjc-arc")
                .flag("-Wno-deprecated-declarations")
                .compile("pc_aquarium_macos");
            for fw in ["Cocoa", "CoreGraphics", "CoreVideo", "CoreFoundation"] {
                println!("cargo:rustc-link-lib=framework={fw}");
            }
        }
    }
}
