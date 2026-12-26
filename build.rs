use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/netpulse.rc");
    println!("cargo:rerun-if-changed=assets/netpulse.ico");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = manifest_dir.join("assets").join("netpulse.rc");
    let include_dir = manifest_dir.join("assets");
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    if target_env == "gnu" {
        let obj_path = out_dir.join("netpulse_res.o");
        let windres = find_windres().expect(
            "windres não encontrado (instale mingw-w64 / x86_64-w64-mingw32-windres para embutir o ícone no .exe)",
        );

        let status = Command::new(&windres)
            .arg("-I")
            .arg(&include_dir)
            .arg("-i")
            .arg(&rc_path)
            .arg("-o")
            .arg(&obj_path)
            .arg("-O")
            .arg("coff")
            .status()
            .expect("Falha ao executar windres");

        assert!(status.success(), "windres falhou ao compilar assets/netpulse.rc");

        println!("cargo:rustc-link-arg-bin=netpulse-gui={}", obj_path.display());
        println!("cargo:rustc-link-arg-bin=netpulse={}", obj_path.display());
    } else if target_env == "msvc" {
        // Native Windows MSVC fallback using rc.exe if available on PATH
        let res_path = out_dir.join("netpulse_res.res");
        if let Ok(status) = Command::new("rc.exe")
            .arg("/I")
            .arg(&include_dir)
            .arg("/fo")
            .arg(&res_path)
            .arg(&rc_path)
            .status()
        {
            if status.success() {
                println!("cargo:rustc-link-arg-bin=netpulse-gui={}", res_path.display());
                println!("cargo:rustc-link-arg-bin=netpulse={}", res_path.display());
            }
        }
    }
}

fn find_windres() -> Option<String> {
    for candidate in ["x86_64-w64-mingw32-windres", "windres"] {
        if Command::new(candidate)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(candidate.to_string());
        }
    }
    None
}
