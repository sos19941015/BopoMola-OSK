use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_file = out_dir.join("app.res");

    let rc_bin = find_rc_exe().unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(&rc_bin)
        .args(["/nologo", "/fo"])
        .arg(&res_file)
        .arg("assets/app.rc")
        .status()
        .expect("Failed to execute Windows Resource Compiler (rc.exe)");

    assert!(status.success(), "rc.exe failed to compile assets/app.rc");
    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}

fn find_rc_exe() -> Option<PathBuf> {
    // 優先使用環境變數 PATH 內的 rc.exe（vcvars64.bat 會自動配置）
    if let Ok(paths) = env::var("PATH") {
        for dir in env::split_paths(&paths) {
            let candidate = dir.join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // 備援：自動搜尋 Windows 10/11 SDK 目錄，即便使用者直接執行 cargo build 不透過 vcvars 也能找到 rc.exe
    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(&kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        for ver_dir in versions.into_iter().rev() {
            let x64_rc = ver_dir.join("x64").join("rc.exe");
            if x64_rc.is_file() {
                return Some(x64_rc);
            }
        }
    }
    None
}
