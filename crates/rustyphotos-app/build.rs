//! Build script compiling Slint UI markup into Rust bindings.

fn main() {
    if let Err(err) = slint_build::compile("ui/app.slint") {
        eprintln!("failed to compile Slint UI: {err}");
        std::process::exit(1);
    }
}
