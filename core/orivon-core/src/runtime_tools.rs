use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeToolsStatus {
    pub ffmpeg_path: Option<String>,
    pub ffprobe_path: Option<String>,
    pub ollama_available: bool,
    pub blender_available: bool,
    pub python_available: bool,
}

fn find_bin(workspace_dir: &Path, name: &str) -> Option<PathBuf> {
    let exe_name = if cfg!(target_os = "windows") {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let local = workspace_dir.join("bin").join(&exe_name);
    if local.exists() {
        return Some(local);
    }
    if name == "ollama" {
        if cfg!(target_os = "windows") {
            if let Ok(la) = std::env::var("LOCALAPPDATA") {
                let p = Path::new(&la).join("Programs").join("Ollama").join("ollama.exe");
                if p.exists() {
                    return Some(p);
                }
            }
        } else {
            for extra in ["/usr/local/bin/ollama", "/opt/homebrew/bin/ollama"] {
                let p = Path::new(extra);
                if p.exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(target_os = "windows") { ';' } else { ':' };
        for dir in path_var.split(sep) {
            let cand = Path::new(dir).join(&exe_name);
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}

pub fn resolve_ffmpeg(workspace_dir: &Path) -> Option<PathBuf> {
    find_bin(workspace_dir, "ffmpeg")
}

pub fn resolve_ffprobe(workspace_dir: &Path) -> Option<PathBuf> {
    find_bin(workspace_dir, "ffprobe")
}

pub fn detect_runtime_tools(workspace_dir: &Path) -> RuntimeToolsStatus {
    let python_ok = find_bin(workspace_dir, "python")
        .and_then(|p| crate::hardware::quiet_cmd(p).arg("--version").output().ok())
        .map(|o| o.status.success())
        .unwrap_or(false);

    RuntimeToolsStatus {
        ffmpeg_path: resolve_ffmpeg(workspace_dir).map(|p| p.to_string_lossy().to_string()),
        ffprobe_path: resolve_ffprobe(workspace_dir).map(|p| p.to_string_lossy().to_string()),
        ollama_available: find_bin(workspace_dir, "ollama").is_some(),
        blender_available: find_bin(workspace_dir, "blender").is_some(),
        python_available: python_ok,
    }
}

/// Installs portable FFmpeg + FFprobe into `workspace_dir/bin/` without requiring admin rights.
pub async fn install_portable_ffmpeg(workspace_dir: &Path) -> Result<String> {
    let bin_dir = workspace_dir.join("bin");
    std::fs::create_dir_all(&bin_dir)?;
    if let Some(existing) = resolve_ffmpeg(workspace_dir) {
        return Ok(format!("FFmpeg already available at {}", existing.display()));
    }

    if cfg!(target_os = "windows") {
        let zip_path = bin_dir.join("ffmpeg-release-essentials.zip");
        let url = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
        let client = reqwest::Client::builder()
            .user_agent("Orivon-RuntimeInstaller/0.1.1")
            .timeout(std::time::Duration::from_secs(300))
            .build()?;
        let bytes = client.get(url).send().await?.error_for_status()?.bytes().await?;
        std::fs::write(&zip_path, &bytes)?;

        let extract_dir = bin_dir.join("ffmpeg_tmp");
        let ps = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force; \
             Get-ChildItem -Path '{}' -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1 | Copy-Item -Destination '{}'; \
             Get-ChildItem -Path '{}' -Recurse -Filter 'ffprobe.exe' | Select-Object -First 1 | Copy-Item -Destination '{}';",
            zip_path.display(),
            extract_dir.display(),
            extract_dir.display(),
            bin_dir.join("ffmpeg.exe").display(),
            extract_dir.display(),
            bin_dir.join("ffprobe.exe").display()
        );
        let status = crate::hardware::quiet_cmd("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()?;
        let _ = std::fs::remove_file(&zip_path);
        let _ = std::fs::remove_dir_all(&extract_dir);
        anyhow::ensure!(status.success() && bin_dir.join("ffmpeg.exe").exists(), "FFmpeg extraction failed");
        return Ok(format!("Installed portable FFmpeg into {}", bin_dir.display()));
    }

    anyhow::bail!("Portable auto-install currently targets Windows x64; on macOS run `brew install ffmpeg`");
}
