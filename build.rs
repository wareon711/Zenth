use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/zenth.rc");
    println!("cargo:rerun-if-changed=assets/zenth.ico");
    println!("cargo:rerun-if-changed=assets/zenth.manifest");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res = out.join("zenth.res");

    let mut rc = PathBuf::from("rc.exe");
    if let Ok(entries) = std::fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin") {
        let mut best: Option<PathBuf> = None;
        for e in entries.flatten() {
            let cand = e.path().join("x64").join("rc.exe");
            if cand.exists() {
                best = Some(cand);
            }
        }
        if let Some(b) = best {
            rc = b;
        }
    }

    let ok = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("assets/zenth.rc")
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if ok && res.exists() {
        println!("cargo:rustc-link-arg={}", res.display());
    }
}
