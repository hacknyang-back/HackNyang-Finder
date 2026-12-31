fn main() {
    for path in [
        "app.manifest",
        "tools/codec.cmd",
        "src/music/decode.cpp",
        "src/visual/image.cpp",
        "src/visual/video.inc",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:app.manifest");
    let result = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", r"tools\codec.cmd"])
        .status()
        .expect("MSVC");
    assert!(result.success(), "MSVC codec build failed");
    println!(
        "cargo:rustc-link-search=native={}",
        std::env::var("OUT_DIR").unwrap()
    );
    println!("cargo:rustc-link-lib=static=decode");
    for name in [
        "windowscodecs",
        "uuid",
        "mfuuid",
        "ole32",
        "shlwapi",
        "winmm",
    ] {
        println!("cargo:rustc-link-lib={name}");
    }
}
