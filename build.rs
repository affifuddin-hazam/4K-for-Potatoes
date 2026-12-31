fn main() {
    // build.cmd compiles the C++ part first.
    println!("cargo:rustc-link-search=native={}/out", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rustc-link-lib=static=shell");
    ["user32", "d3d12", "dxgi"].iter().for_each(|l| println!("cargo:rustc-link-lib={l}"));
    println!("cargo:rerun-if-changed=out/shell.lib");
}
