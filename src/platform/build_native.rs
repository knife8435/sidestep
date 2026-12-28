use std::{env, path::PathBuf, process::Command};

pub fn build(target: &str) {
    let (source, libraries): (&str, &[&str]) = match target {
        "macos" => ("src/platform/macos.m", &[]),
        "linux" => (
            "src/platform/linux.c",
            &["X11", "Xrender", "Xfixes", "Xrandr"],
        ),
        _ => return,
    };
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed=src/platform/bridge.h");
    println!("cargo:rerun-if-env-changed=CC");
    println!("cargo:rerun-if-env-changed=AR");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("sidestep-desktop.o");
    let mut cc;
    if target == "macos" {
        cc = Command::new("xcrun");
        cc.args(["--sdk", "macosx", "clang", "-fobjc-arc", "-arch"]);
        cc.arg(match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
            "aarch64" => "arm64",
            "x86_64" => "x86_64",
            _ => panic!("Unsupported macOS architecture"),
        });
    } else {
        cc = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()));
        cc.args(["-D_POSIX_C_SOURCE=200809L", "-std=c11"]);
    }
    assert!(cc
        .args(["-fPIC", "-Wall", "-Wextra", "-O2", "-c", source, "-o"])
        .arg(&object)
        .status()
        .expect("Could not launch the native compiler")
        .success());
    let mut ar = if target == "macos" {
        let mut ar = Command::new("xcrun");
        ar.arg("ar");
        ar
    } else {
        Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()))
    };
    assert!(ar
        .arg("crs")
        .arg(out.join("libsidestep_desktop.a"))
        .arg(object)
        .status()
        .expect("Could not launch the native archiver")
        .success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=sidestep_desktop");
    for library in libraries {
        println!("cargo:rustc-link-lib=dylib={library}");
    }
    if target == "macos" {
        for framework in ["AppKit", "CoreGraphics", "Carbon", "IOKit"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
        println!("cargo:rustc-link-lib=dylib=objc");
    }
}
