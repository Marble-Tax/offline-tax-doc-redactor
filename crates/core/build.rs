//! ONNX Runtime's Mac build checks the OS version through a helper in Apple's
//! compiler runtime, which rustc does not link by itself.

use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = Command::new("xcrun").args(["clang", "--print-runtime-dir"]).output().expect("Xcode command line tools are required");
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert!(
        std::path::Path::new(&dir).join("libclang_rt.osx.a").exists(),
        "libclang_rt.osx.a not found in {dir:?}"
    );
    println!("cargo:rustc-link-search=native={dir}");
    println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
}
