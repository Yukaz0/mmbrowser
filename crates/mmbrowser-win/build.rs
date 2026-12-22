// Links the icon and manifest that scripts/build-windows.sh compiled with `zig rc`.
fn main() {
    println!("cargo:rerun-if-env-changed=MMB_WIN_RES");
    if let Ok(res) = std::env::var("MMB_WIN_RES") {
        println!("cargo:rerun-if-changed={res}");
        println!("cargo:rustc-link-arg-bins={res}");
    }
}
