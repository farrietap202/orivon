use anyhow::Result;
use std::path::PathBuf;
use std::process::Command;

static DESKTOP_EXE: &[u8] = include_bytes!("../../../apps/desktop/src-tauri/target/release/orivon-desktop.exe");
// Empty when the desktop exe links the WebView2 loader statically (MSVC builds); see build.rs.
static WEBVIEW2_DLL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll"));
static API_EXE: &[u8] = include_bytes!("../../../target/release/orivon-api.exe");
static ICON_ICO: &[u8] = include_bytes!("../../../apps/desktop/src-tauri/icons/icon.ico");

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mut no_launch = false;
    let mut custom_dir: Option<PathBuf> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--no-launch" => no_launch = true,
            "--dir" if i + 1 < args.len() => {
                custom_dir = Some(PathBuf::from(&args[i + 1]));
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }

    let install_dir = if let Some(d) = custom_dir {
        d
    } else {
        let local_app = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
        PathBuf::from(local_app).join("Orivon")
    };

    println!("==============================================");
    println!("  ORIVON Setup v{} (Autonomous AI Media OS)", env!("CARGO_PKG_VERSION"));
    println!("  Installing to: {}", install_dir.display());
    println!("==============================================");

    if !no_launch {
        // Close running Orivon instances cleanly and silently so self-updates never fail or print console noise
        let _ = Command::new("taskkill")
            .args(["/IM", "orivon-desktop.exe", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = Command::new("taskkill")
            .args(["/IM", "orivon-api.exe", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        std::thread::sleep(std::time::Duration::from_millis(700));
    }

    std::fs::create_dir_all(&install_dir)?;
    let desktop_path = install_dir.join("orivon-desktop.exe");
    let webview_dll_path = install_dir.join("WebView2Loader.dll");
    let api_path = install_dir.join("orivon-api.exe");
    let icon_path = install_dir.join("orivon.ico");

    std::fs::write(&desktop_path, DESKTOP_EXE)?;
    if !WEBVIEW2_DLL.is_empty() {
        std::fs::write(&webview_dll_path, WEBVIEW2_DLL)?;
    }
    std::fs::write(&api_path, API_EXE)?;
    std::fs::write(&icon_path, ICON_ICO)?;

    // Uninstaller script
    let uninstall_cmd = install_dir.join("Uninstall-Orivon.cmd");
    let uninstall_body = format!(
        "@echo off\r\ntaskkill /IM orivon-desktop.exe /F >nul 2>&1\r\ntaskkill /IM orivon-api.exe /F >nul 2>&1\r\nreg delete \"HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Orivon\" /f >nul 2>&1\r\nrmdir /S /Q \"{}\"\r\n",
        install_dir.display()
    );
    std::fs::write(&uninstall_cmd, uninstall_body)?;

    if !no_launch {
        let ps = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $desk = [Environment]::GetFolderPath('Desktop'); \
             $s1 = $ws.CreateShortcut((Join-Path $desk 'Orivon.lnk')); \
             $s1.TargetPath = '{}'; $s1.WorkingDirectory = '{}'; $s1.IconLocation = '{}'; $s1.Save(); \
             $sm = [Environment]::GetFolderPath('Programs'); \
             $s2 = $ws.CreateShortcut((Join-Path $sm 'Orivon.lnk')); \
             $s2.TargetPath = '{}'; $s2.WorkingDirectory = '{}'; $s2.IconLocation = '{}'; $s2.Save();",
            desktop_path.display(), install_dir.display(), icon_path.display(),
            desktop_path.display(), install_dir.display(), icon_path.display()
        );
        let _ = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();

        let reg_key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Orivon";
        let _ = Command::new("reg").args(["add", reg_key, "/v", "DisplayName", "/t", "REG_SZ", "/d", "Orivon — Autonomous AI Media OS", "/f"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        let _ = Command::new("reg").args(["add", reg_key, "/v", "DisplayVersion", "/t", "REG_SZ", "/d", env!("CARGO_PKG_VERSION"), "/f"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        let _ = Command::new("reg").args(["add", reg_key, "/v", "Publisher", "/t", "REG_SZ", "/d", "Orivon", "/f"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
        let _ = Command::new("reg").args(["add", reg_key, "/v", "UninstallString", "/t", "REG_SZ", "/d", &uninstall_cmd.to_string_lossy(), "/f"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();

        // Allow local Wi-Fi pairing from Android CEO Remote (silent & non-fatal if non-admin)
        let _ = Command::new("netsh")
            .args(["advfirewall", "firewall", "add", "rule", "name=Orivon LAN API", "dir=in", "action=allow", "protocol=TCP", "localport=47821", "profile=private"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = Command::new("netsh")
            .args(["advfirewall", "firewall", "add", "rule", "name=Orivon LAN Discovery", "dir=in", "action=allow", "protocol=UDP", "localport=47822", "profile=private"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();

        println!("Installation complete. Launching Orivon...");
        let _ = Command::new(&desktop_path).current_dir(&install_dir).spawn();
    } else {
        println!("Silent extraction complete (--no-launch).");
    }

    Ok(())
}
