//! Build script compiling Slint UI markup and embedding the Windows `.ico` resource.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=ui/app.slint");
    println!("cargo:rerun-if-changed=ui/controls.slint");
    println!("cargo:rerun-if-changed=ui/icons.slint");
    println!("cargo:rerun-if-changed=assets_app.rc");
    println!("cargo:rerun-if-changed=../../assets/rustyphotos.ico");

    if let Err(err) = slint_build::compile("ui/app.slint") {
        eprintln!("failed to compile Slint UI: {err}");
        std::process::exit(1);
    }

    embed_windows_icon();
}

fn embed_windows_icon() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let obj_path = PathBuf::from(&out_dir).join("rustyphotos_icon.o");
    let status = Command::new("windres")
        .args(["assets_app.rc", "-O", "coff", "-o"])
        .arg(&obj_path)
        .status();

    if let Ok(st) = status
        && st.success()
        && obj_path.exists()
    {
        println!("cargo:rustc-link-arg-bins={}", obj_path.display());
    } else {
        println!("cargo:warning=windres unavailable; skipping embedded Windows EXE icon");
    }
}
