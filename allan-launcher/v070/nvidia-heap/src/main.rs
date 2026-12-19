// Alan LMB V2 — standalone NVIDIA shader heap helper (GPL-3.0-or-later).
// Delegates directly to Larp More Better's official `larp.exe nv-profile` command
// with an embedded Windows UAC (requireAdministrator) manifest so users do not
// need to run the full launcher elevated.

use std::env;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

enum Mode {
    Set(u32),
    Check,
    Remove,
}

fn find_larp_exe(base: &Path) -> Option<PathBuf> {
    let candidates = [
        base.join("bin").join("larp.exe"),
        base.join("LarpMoreBetter-0.7.0-hotfix2")
            .join("bin")
            .join("larp.exe"),
        base.join("LMB-0.7.0-hotfix2")
            .join("LarpMoreBetter-0.7.0-hotfix2")
            .join("bin")
            .join("larp.exe"),
        base.join("larp.exe"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn run_nv_profile(larp: &Path, args: &[&str]) -> io::Result<(bool, String)> {
    let out = Command::new(larp)
        .arg("nv-profile")
        .args(args)
        .output()?;
    let mut lines = Vec::new();
    for chunk in [out.stdout, out.stderr] {
        let text = String::from_utf8_lossy(&chunk);
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.contains("INFO larp_core::logging:")
                || trimmed.contains("INFO larp: global allocator:")
                || trimmed.contains("INFO larp_core::large_pages:")
            {
                continue;
            }
            lines.push(trimmed.to_owned());
        }
    }
    Ok((out.status.success(), lines.join("\n")))
}

fn pause_if_needed(pause: bool) {
    if !pause {
        return;
    }
    print!("\nPresiona Enter para cerrar / Press Enter to close...");
    let _ = io::stdout().flush();
    let mut buf = String::new();
    let _ = io::stdin().read_line(&mut buf);
}

fn main() -> ExitCode {
    let mut mode = Mode::Set(2048);
    let mut pause = true;
    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--mb" => match it.next().as_deref() {
                Some("1024") => mode = Mode::Set(1024),
                Some("2048") => mode = Mode::Set(2048),
                _ => {
                    eprintln!("Error: --mb debe ser 1024 o 2048.");
                    return ExitCode::from(2);
                }
            },
            "--check" => {
                mode = Mode::Check;
                pause = false;
            }
            "--remove" => mode = Mode::Remove,
            "--no-pause" => pause = false,
            "-h" | "--help" => {
                println!("Alan LMB V2 — NVIDIA Shader Heap Helper");
                println!("Uso / Usage: allan-nvidia-heap.exe [--mb 2048|1024 | --check | --remove] [--no-pause]");
                println!("Por defecto aplica 2048 MiB para larp.exe y larp-znver5.exe.");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("Opcion desconocida / Unknown option: {other}");
                return ExitCode::from(2);
            }
        }
    }

    println!("=== Alan LMB V2 — NVIDIA Shader Heap Helper ===");
    let exe_dir = match env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        Some(d) => d,
        None => {
            eprintln!("No se pudo determinar la carpeta del ejecutable.");
            pause_if_needed(pause);
            return ExitCode::from(1);
        }
    };

    let larp = match find_larp_exe(&exe_dir) {
        Some(p) => p,
        None => {
            eprintln!("No se encontro bin\\larp.exe cerca de {}", exe_dir.display());
            eprintln!("Coloca allan-nvidia-heap.exe dentro de tu carpeta de Alan LMB V2.");
            pause_if_needed(pause);
            return ExitCode::from(1);
        }
    };

    println!("Motor / Engine: {}", larp.display());
    if let Ok((_, status)) = run_nv_profile(&larp, &[]) {
        if !status.is_empty() {
            println!("Actual / Current:\n{status}");
        }
    }

    let ok = match mode {
        Mode::Check => true,
        Mode::Set(mb) => {
            let mb_str = mb.to_string();
            println!(
                "\nAplicando {mb} MiB + Prefer Maximum Performance + DXCache ilimitado (larp.exe + larp-znver5.exe)..."
            );
            match run_nv_profile(
                &larp,
                &[
                    "--mb",
                    &mb_str,
                    "--exe",
                    "larp-znver5.exe",
                    "--set",
                    "0x1057EB71=0x1",
                    "--set",
                    "0x00AC8497=0xFFFFFFFF",
                ],
            ) {
                Ok((success, msg)) => {
                    if !msg.is_empty() {
                        println!("{msg}");
                    }
                    if success {
                        println!(
                            "\nOK: perfil NVIDIA actualizado ({mb} MiB heap + Max Performance + DXCache ilimitado)."
                        );
                    } else {
                        eprintln!("\nError al aplicar el perfil NVIDIA (requiere GPU NVIDIA y permisos de Administrador).");
                    }
                    success
                }
                Err(e) => {
                    eprintln!("\nError ejecutando larp.exe: {e}");
                    false
                }
            }
        }
        Mode::Remove => {
            println!("\nEliminando perfil NVIDIA...");
            match run_nv_profile(&larp, &["--remove"]) {
                Ok((success, msg)) => {
                    if !msg.is_empty() {
                        println!("{msg}");
                    }
                    success
                }
                Err(e) => {
                    eprintln!("\nError ejecutando larp.exe: {e}");
                    false
                }
            }
        }
    };

    pause_if_needed(pause);
    if ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
}
