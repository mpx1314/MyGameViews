//! Embeds the application icon and version info into the Windows executable.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let assets = manifest.join("assets");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let out_res = out_dir.join("mygameviews.res");

    let Some(rc_exe) = find_rc() else {
        println!(
            "cargo:warning=rc.exe not found; building without exe icon/version resource"
        );
        return;
    };

    let status = Command::new(&rc_exe)
        .current_dir(&assets)
        .arg("/nologo")
        .arg("/fo")
        .arg(&out_res)
        .arg("app.rc")
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", out_res.display());
        }
        Ok(s) => println!(
            "cargo:warning=rc.exe failed with {s}; building without exe icon/version resource"
        ),
        Err(err) => println!(
            "cargo:warning=could not run rc.exe ({err}); building without exe icon/version resource"
        ),
    }
}

fn find_rc() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("RC") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let mut roots: Vec<PathBuf> = Vec::new();
    for var in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(pf) = std::env::var_os(var) {
            roots.push(PathBuf::from(pf).join("Windows Kits").join("10").join("bin"));
        }
    }
    roots.push(PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin"));

    // The x64 toolchain is what the supported Windows target needs; prefer the
    // newest SDK version found under Windows Kits.
    let mut best: Option<((u64, u64, u64, u64), PathBuf)> = None;
    for root in roots {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let version = parse_version(&entry.file_name().to_string_lossy());
            let candidate = dir.join("x64").join("rc.exe");
            if !candidate.is_file() {
                continue;
            }
            let better = match &best {
                Some((current, _)) => version > *current,
                None => true,
            };
            if better {
                best = Some((version, candidate));
            }
        }
    }
    best.map(|(_, path)| path)
}

fn parse_version(name: &str) -> (u64, u64, u64, u64) {
    let mut parts = name.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}
