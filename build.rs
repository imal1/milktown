use std::process::Command;
use std::{env, path::PathBuf};
fn main() {
    assert_eq!(
        env::var("TARGET").unwrap(),
        "aarch64-apple-darwin",
        "Milktown requires Apple Silicon"
    );
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=native");
    let obj = out.join("mac.o");
    let mut clang = Command::new("xcrun");
    clang.arg("clang");
    println!("cargo:rerun-if-env-changed=MILKTOWN_NATIVE_COVERAGE");
    if env::var("PROFILE").as_deref() == Ok("debug")
        && env::var("MILKTOWN_NATIVE_COVERAGE").as_deref() == Ok("1")
    {
        clang.args([
            "-fprofile-instr-generate",
            "-fcoverage-mapping",
            "-DMILKTOWN_NATIVE_COVERAGE",
        ]);
        println!("cargo:rerun-if-changed=tools/coverage/web.m");
        println!("cargo:rustc-link-arg=-fprofile-instr-generate");
    }
    assert!(
        clang
            .args([
                "-arch",
                "arm64",
                "-mmacosx-version-min=12.0",
                "-Werror=unguarded-availability",
                "-fobjc-arc",
                "-fblocks",
                "-Os",
                "-fvisibility=hidden",
                "-c",
                "native/mac.m",
                "-o"
            ])
            .arg(&obj)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("xcrun")
            .args(["ar", "rcs"])
            .arg(out.join("libmilk_mac.a"))
            .arg(obj)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=milk_mac");
    for f in [
        "AppKit",
        "Contacts",
        "ContactsUI",
        "WebKit",
        "QuartzCore",
        "PDFKit",
        "ImageIO",
        "AVFoundation",
        "CoreText",
        "CoreMedia",
        "CoreVideo",
        "Accelerate",
        "JavaScriptCore",
    ] {
        println!("cargo:rustc-link-lib=framework={f}");
    }
    println!("cargo:rustc-link-lib=compression");
}
