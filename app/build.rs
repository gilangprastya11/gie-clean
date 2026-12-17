fn main() {
    // The window's files are built into the exe, so rebuild when any of them changes.
    println!("cargo:rerun-if-changed=ui");
    tauri_build::build()
}
