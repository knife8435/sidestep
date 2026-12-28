use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[path = "src/platform/build_native.rs"]
mod build_native;

// Resolve rc.exe without requiring a Developer Command Prompt.
fn rc() -> PathBuf {
    if let Some(path) = env::var_os("RC") {
        return path.into();
    }
    if let Some(root) = env::var_os("ProgramFiles(x86)") {
        let kits = PathBuf::from(root).join(r"Windows Kits\10\bin");
        if let Ok(items) = kits.read_dir() {
            if let Some(exe) = items
                .flatten()
                .map(|p| p.path().join(r"x64\rc.exe"))
                .filter(|p| p.is_file())
                .max()
            {
                return exe;
            }
        }
    }
    "rc.exe".into()
}

fn locales(out: &Path) {
    println!("cargo:rerun-if-changed=locales");
    let mut paths: Vec<_> = fs::read_dir("locales")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    paths.sort();
    let mut source = String::from("[\n");
    for path in paths {
        let id = path.file_stem().unwrap().to_str().unwrap();
        let data = fs::read_to_string(&path).unwrap();
        assert!(!id.eq_ignore_ascii_case("system"));
        source.push_str(&format!("    ({id:?}, {data:?}),\n"));
    }
    source.push(']');
    fs::write(out.join("locales.rs"), source).unwrap();
}

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    locales(&out);
    let target = env::var("CARGO_CFG_TARGET_OS").unwrap();
    if target != "windows" {
        build_native::build(&target);
        return;
    }
    for path in [
        "assets/pip/Pip.ico",
        "resources/app.manifest",
        "sidestep.rc",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=SIDESTEP_RELEASE_NOTICES");
    println!("cargo:rerun-if-env-changed=SIDESTEP_WEB_PAYLOAD");
    // Cargo uses numeric build metadata for the optional Windows revision.
    let cargo = env!("CARGO_PKG_VERSION");
    let version = cargo.replace('+', ".");
    let file_version = if cargo.contains('+') {
        version.clone()
    } else {
        format!("{version}.0")
    };
    assert_eq!(file_version.split('.').count(), 4);
    for part in file_version.split('.') {
        assert_eq!(
            part.parse::<u16>()
                .expect("numeric Windows version")
                .to_string(),
            part
        );
    }
    println!("cargo:rustc-env=SIDESTEP_VERSION={version}");
    let manifest = fs::read_to_string("resources/app.manifest")
        .unwrap()
        .replace("@FILE_VERSION@", &file_version);
    fs::write(out.join("sidestep.manifest"), manifest).unwrap();
    let mut script = fs::read_to_string("sidestep.rc")
        .unwrap()
        .replace("@VERSION@", &version)
        .replace("@FILE_VERSION@", &file_version)
        .replace("@NUM@", &file_version.replace('.', ","));
    if let Some(notices) = env::var_os("SIDESTEP_RELEASE_NOTICES") {
        let source = PathBuf::from(notices);
        println!("cargo:rerun-if-changed={}", source.display());
        fs::copy(source, out.join("notices.txt")).expect("Cannot read the release notices");
        script.push_str("\n100 RCDATA \"notices.txt\"\n");
    }
    if cfg!(feature = "standalone") {
        resource(
            &out,
            &script,
            "Sidestep",
            "Sidestep-Portable-win-x64.exe",
            "Sidestep",
        );
    } else {
        resource(&out, &script, "Sidestep", "Sidestep.exe", "Sidestep");
    }
    if cfg!(feature = "web-setup") {
        // Plain development builds and tests never inherit a stale release pin.
        let payload = env::var_os("SIDESTEP_WEB_PAYLOAD").map(PathBuf::from);
        for name in ["Sidestep.msi", "payload.json"] {
            let dest = out.join(name);
            if let Some(dir) = &payload {
                let source = dir.join(name);
                println!("cargo:rerun-if-changed={}", source.display());
                fs::copy(source, dest).expect("Cannot read the pinned release payload");
            } else {
                fs::write(dest, []).unwrap();
            }
        }
        resource(
            &out,
            &script,
            "SidestepSetup",
            "Sidestep-Setup-win-x64.exe",
            "Sidestep Setup",
        );
    }
}

fn resource(out: &Path, script: &str, binary: &str, filename: &str, description: &str) {
    let res = out.join(format!("{binary}.res"));
    let rc_file = out.join(format!("{binary}.rc"));
    let body = script
        .replace("@BINARY@", binary)
        .replace("@FILENAME@", filename)
        .replace("@DESCRIPTION@", description);
    fs::write(&rc_file, body).unwrap();
    assert!(Command::new(rc())
        .arg("/nologo")
        .arg("/i")
        .arg(out)
        .arg("/fo")
        .arg(&res)
        .arg(rc_file)
        .status()
        .expect("Install the Windows SDK or set RC to the path of rc.exe")
        .success());
    println!("cargo:rustc-link-arg-bin={binary}={}", res.display());
    println!("cargo:rustc-link-arg-bin={binary}=/MANIFEST:NO");
}
