use crate::{config, shortcut};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub fn path() -> PathBuf {
    config::home()
        .join("desktop-shell-runtime")
        .join("launcher.exe")
}

fn resolve(root: &Path, manifest: &Value) -> Result<(PathBuf, PathBuf), String> {
    let invalid = "启动清单无效，请手动运行 dsh web 以修复。";
    let directory = manifest["directory"].as_str().ok_or(invalid)?;
    let (version, digest) = directory
        .strip_prefix("rust-v")
        .and_then(|s| s.rsplit_once('-'))
        .ok_or(invalid)?;
    if semver::Version::parse(version).is_err()
        || digest.len() != 16
        || !digest.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid.into());
    }
    let package = PathBuf::from(manifest["packageRoot"].as_str().ok_or(invalid)?);
    if !package.is_absolute() {
        return Err(invalid.into());
    }
    Ok((root.join(directory).join("dsh-shell.exe"), package))
}

// Only the stable copy dispatches. The versioned child takes the normal instance lock.
pub fn dispatch() -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if !exe
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("launcher.exe"))
    {
        return Ok(false);
    }
    let root = exe.parent().ok_or("无法定位启动目录")?;
    let home = root.parent().ok_or("无法定位 DSH 用户目录")?;
    let manifest: Value = std::fs::read(root.join("current.json"))
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .ok_or("找不到有效的启动清单，请手动运行 dsh web 以修复。")?;
    let (shell, package) = resolve(root, &manifest)?;
    std::process::Command::new(shell)
        .arg("--launch")
        .current_dir(home)
        .env("DSH_HOME", home)
        .env("DSH_SHELL_PLUGIN_DIR", package)
        .spawn()
        .map_err(|e| format!("启动桌面壳失败：{e}。请手动运行 dsh web 以修复。"))?;
    Ok(true)
}

#[derive(Default)]
pub enum LaunchGate {
    #[default]
    Idle,
    Opening,
    Finished(Instant),
}

impl LaunchGate {
    pub fn begin(&mut self, now: Instant) -> bool {
        if matches!(self, Self::Opening)
            || matches!(self, Self::Finished(t) if now.duration_since(*t) < Duration::from_secs(1))
        {
            return false;
        }
        *self = Self::Opening;
        true
    }
    pub fn finish(&mut self, now: Instant) {
        *self = Self::Finished(now);
    }
}

pub fn manage(action: &str) -> Result<(), String> {
    let launcher = path();
    if action == "removeShortcut" {
        return shortcut::remove(&launcher);
    }
    if !launcher.is_file() {
        return Err("启动器缺失，请手动重启 dsh web 后再试。".into());
    }
    if action == "promptShortcut" {
        if shortcut::status(&launcher)? == shortcut::Status::Owned {
            return Ok(());
        }
        let answer = rfd::MessageDialog::new()
            .set_title("DeepSeek Harness")
            .set_description(concat!(
                "创建桌面快捷方式？\n\n",
                "以后双击桌面图标即可启动 DSH 并打开工作界面。也可以稍后从托盘创建。"
            ))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if answer != rfd::MessageDialogResult::Yes {
            return Ok(());
        }
    }
    shortcut::create(&launcher)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manifest_selects_only_versioned_shells_inside_runtime() {
        let root = Path::new(r"C:/用户 数据/desktop-shell-runtime");
        let good = "rust-v0.6.1-0123456789abcdef";
        let spec = |name: &str| json!({"directory":name,"packageRoot":r"C:/插件"});
        let (exe, package) = resolve(root, &spec(good)).unwrap();
        assert_eq!(exe, root.join(good).join("dsh-shell.exe"));
        assert_eq!(package, Path::new(r"C:/插件"));
        for bad in [
            "",
            "..",
            r"../rust-v0.6.1-0123456789abcdef",
            "rust-v0.6.1-xyz",
            "rust-v1.0.0-0123456789abcdef/other",
        ] {
            assert!(resolve(root, &spec(bad)).is_err());
        }
        assert!(resolve(root, &json!({"directory":good,"packageRoot":".."})).is_err());
    }

    #[test]
    fn rapid_open_requests_are_coalesced_until_completion_and_cooldown() {
        let mut gate = LaunchGate::default();
        let now = Instant::now();
        assert!(gate.begin(now));
        assert!(!gate.begin(now + Duration::from_secs(20)));
        gate.finish(now + Duration::from_secs(21));
        assert!(!gate.begin(now + Duration::from_millis(21200)));
        assert!(gate.begin(now + Duration::from_secs(23)));
    }
}
