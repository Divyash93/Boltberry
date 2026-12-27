//! Puts Microsoft's small C library into the program. Without this, a finished game would only
//! start on computers where somebody installed it ("VCRUNTIME140.dll was not found").

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    // The rest of it ("ucrt") is a part of Windows since Windows 10, so it stays outside.
    for not in ["libvcruntimed", "vcruntime", "vcruntimed", "libcmtd", "msvcrt", "msvcrtd", "libucrt", "libucrtd"] {
        println!("cargo:rustc-link-arg=/NODEFAULTLIB:{not}.lib");
    }
    for lib in ["libcmt", "libvcruntime", "ucrt"] {
        println!("cargo:rustc-link-arg=/DEFAULTLIB:{lib}.lib");
    }
}
