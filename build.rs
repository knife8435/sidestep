use std::{env, fs, path::PathBuf, process::Command};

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

fn main() {
    for path in [
        "assets/pip/Pip.ico",
        "resources/app.manifest",
        "sidestep.rc",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let res = out.join("sidestep.res");
    let rc_file = out.join("sidestep.rc");
    let version = env!("CARGO_PKG_VERSION");
    let manifest = fs::read_to_string("resources/app.manifest")
        .unwrap()
        .replace("@VERSION@", version);
    fs::write(out.join("sidestep.manifest"), manifest).unwrap();
    let script = fs::read_to_string("sidestep.rc")
        .unwrap()
        .replace("@VERSION@", version)
        .replace("@NUM@", &version.replace('.', ","));
    fs::write(&rc_file, script).unwrap();
    assert!(Command::new(rc())
        .arg("/nologo")
        .arg("/i")
        .arg(&out)
        .arg("/fo")
        .arg(&res)
        .arg(rc_file)
        .status()
        .expect("Install the Windows SDK or set RC to the path of rc.exe")
        .success());
    println!("cargo:rustc-link-arg={}", res.display());
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
}
