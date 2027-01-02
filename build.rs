fn main() {
    for path in [
        "app.manifest",
        "tools/codec.cmd",
        "src/music/decode.cpp",
        "src/visual/image.cpp",
        "src/visual/video.inc",
        "src/home/draw.cpp",
        "src/home/shell.cpp",
        "assets/app.rc",
        "assets/finder.ico",
        "Cargo.toml",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    // 실행 파일의 PE 시간 표식이 빌드 시각에 따라 달라지지 않게 한다.
    println!("cargo:rustc-link-arg-bins=/Brepro");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:app.manifest");
    // 아이콘과 버전 정보. 버전은 Cargo.toml 하나에서만 정한다.
    let part = |k| std::env::var(k).unwrap();
    let (a, b, c) = (
        part("CARGO_PKG_VERSION_MAJOR"),
        part("CARGO_PKG_VERSION_MINOR"),
        part("CARGO_PKG_VERSION_PATCH"),
    );
    let out = part("OUT_DIR");
    std::fs::write(
        format!("{out}/version.h"),
        format!(
            "#define V_NUM {a},{b},{c},0\n#define V_TEXT \"{}\"\n",
            part("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    println!("cargo:rustc-link-arg-bins={out}\\app.res");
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
        "d2d1",
        "dwrite",
        "shell32",
    ] {
        println!("cargo:rustc-link-lib={name}");
    }
}
