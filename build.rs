use std::{env, path::PathBuf, process::Command};
fn output(cmd: &str, args: &[&str]) -> String {
    let o = Command::new(cmd)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{cmd}: {e}"));
    if !o.status.success() {
        panic!(
            "{cmd} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr)
        );
    }
    String::from_utf8(o.stdout).unwrap().trim().to_owned()
}
fn run(c: &mut Command) {
    let s = c.status().expect("could not start build command");
    assert!(s.success(), "build command failed: {c:?}");
}
fn main() {
    if env::var_os("CARGO_FEATURE_WAYLAND").is_none() {
        return;
    }
    for p in [
        "wayland/native/backend.c",
        "wayland/native/bridge.h",
        "wayland/native/input.inc",
        "wayland/native/lock.inc",
        "wayland/protocol/tablet-v2.xml",
        "wayland/protocol/wlr-layer-shell-unstable-v1.xml",
        "wayland/protocol/xdg-shell.xml",
        "wayland/protocol/cursor-shape-v1.xml",
    ] {
        println!("cargo:rerun-if-changed={p}");
    }
    for k in [
        "ANYTHINGWM_CFLAGS",
        "ANYTHINGWM_LIBS",
        "CC",
        "AR",
        "PKG_CONFIG",
        "WAYLAND_SCANNER",
    ] {
        println!("cargo:rerun-if-env-changed={k}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let pkg = env::var("PKG_CONFIG").unwrap_or("pkg-config".into());
    let scanner = env::var("WAYLAND_SCANNER").unwrap_or("wayland-scanner".into());
    for (xml, header) in [
        (
            PathBuf::from("wayland/protocol/tablet-v2.xml"),
            "tablet-v2-protocol.h",
        ),
        (
            PathBuf::from("wayland/protocol/xdg-shell.xml"),
            "xdg-shell-protocol.h",
        ),
        (
            PathBuf::from("wayland/protocol/wlr-layer-shell-unstable-v1.xml"),
            "wlr-layer-shell-unstable-v1-protocol.h",
        ),
        (
            PathBuf::from("wayland/protocol/cursor-shape-v1.xml"),
            "cursor-shape-v1-protocol.h",
        ),
    ] {
        run(Command::new(&scanner)
            .arg("server-header")
            .arg(xml)
            .arg(out.join(header)));
    }
    let packages = ["wlroots-0.18", "wayland-server", "xkbcommon"];
    let cflags = env::var("ANYTHINGWM_CFLAGS").unwrap_or_else(|_| {
        let mut a = vec!["--cflags"];
        a.extend(packages);
        output(&pkg, &a)
    });
    let libs = env::var("ANYTHINGWM_LIBS").unwrap_or_else(|_| {
        let mut a = vec!["--libs"];
        a.extend(packages);
        output(&pkg, &a)
    });
    let cc = env::var("CC").unwrap_or("cc".into());
    run(Command::new(cc)
        .args([
            "-std=c11",
            "-D_POSIX_C_SOURCE=200809L",
            "-DWLR_USE_UNSTABLE",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Wno-unused-parameter",
            "-fPIC",
            "-ffunction-sections",
            "-fdata-sections",
        ])
        .args(cflags.split_whitespace())
        .arg("-I")
        .arg(&out)
        .args(["-c", "wayland/native/backend.c", "-o"])
        .arg(out.join("backend.o")));
    run(Command::new(env::var("AR").unwrap_or("ar".into()))
        .arg("crs")
        .arg(out.join("libwanythingwm_backend.a"))
        .arg(out.join("backend.o")));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=wanythingwm_backend");
    for flag in libs.split_whitespace() {
        if let Some(p) = flag.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={p}");
        } else if let Some(l) = flag.strip_prefix("-l") {
            println!("cargo:rustc-link-lib={l}");
        } else {
            println!("cargo:rustc-link-arg={flag}");
        }
    }
}
