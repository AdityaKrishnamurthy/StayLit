#![forbid(unsafe_code)]
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join(r"Windows Kits\10");
    let mut versions: Vec<_> = fs::read_dir(kits.join("bin"))
        .expect("Windows 10 or 11 SDK missing")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(r"x64\rc.exe").exists())
        .collect();
    versions.sort();
    let bin = versions.last().expect("Install the x64 Windows SDK");
    let includes = kits.join("Include").join(bin.file_name().unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("staylit.res");
    let mut rc = Command::new(bin.join(r"x64\rc.exe"));
    rc.arg("/nologo")
        .arg("/I")
        .arg(includes.join("um"))
        .arg("/I")
        .arg(includes.join("shared"));
    assert!(
        rc.arg("/fo")
            .arg(&out)
            .arg("assets/staylit.rc")
            .status()
            .expect("rc.exe")
            .success()
    );
    println!("cargo:rustc-link-arg-bin=staylit={}", out.display());
    println!("cargo:rustc-link-arg-bin=staylit=/MANIFEST:NO");
}
