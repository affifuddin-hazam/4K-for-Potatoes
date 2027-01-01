fn main() {
    // build.cmd compiles the C++ part first.
    println!("cargo:rustc-link-search=native={}/out", std::env::var("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rustc-link-lib=static=shell");
    ["user32", "d3d12", "dxgi"].iter().for_each(|l| println!("cargo:rustc-link-lib={l}"));
    // ViceHook.dll is named, but not needed to be loaded (shell.cpp says why).
    println!("cargo:rustc-link-lib=dylib=ViceHook");
    println!("cargo:rustc-link-lib=dylib=delayimp");
    println!("cargo:rustc-link-arg=/DELAYLOAD:ViceHook.dll");
    println!("cargo:rustc-link-arg=/IGNORE:4199");
    println!("cargo:rerun-if-changed=out/shell.lib");
}
