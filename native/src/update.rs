use semver::Version;
use serde_json::Value;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const REPO: &str = "https://github.com/lzd-loostone/dsh-clean-desktop-shell";
const RELEASES: &str =
    "https://api.github.com/repos/lzd-loostone/dsh-clean-desktop-shell/releases/latest";
const NPM: &str = "https://registry.npmjs.org/dsh-clean-desktop-shell";
const UPDATE_SUCCESS: &str = "更新完成。请先退出桌面壳，再重启 dsh web，使新版本生效。";

fn report_update_success(progress: &impl Fn(&str, &str, &str)) {
    progress("插件更新", UPDATE_SUCCESS, "ok");
}

fn coerce_version(s: &str) -> Option<Version> {
    let start = s.find(|c: char| c.is_ascii_digit())?;
    let mut numbers = [0u64; 3];
    let mut rest = &s[start..];
    for (i, number) in numbers.iter_mut().enumerate() {
        let n = rest.bytes().take_while(|c| c.is_ascii_digit()).count();
        if n == 0 {
            break;
        }
        *number = rest[..n].parse().ok()?;
        rest = &rest[n..];
        if i == 2 || !rest.starts_with('.') {
            break;
        }
        rest = &rest[1..];
    }
    Some(Version::new(numbers[0], numbers[1], numbers[2]))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (coerce_version(latest), coerce_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn package_manager(exists: impl Fn(&str) -> bool) -> Option<&'static str> {
    if exists("pnpm-lock.yaml") {
        Some("pnpm")
    } else if exists("package-lock.json") {
        Some("npm")
    } else if exists("yarn.lock") {
        Some("yarn")
    } else if exists("bun.lockb") || exists("bun.lock") {
        Some("bun")
    } else {
        None
    }
}

fn update_commands(pm: &str, name: &str) -> Vec<String> {
    let q = serde_json::to_string(name).unwrap_or_default();
    match pm {
        "pnpm" => vec![
            format!("pnpm update {q} --latest --config.minimumReleaseAge=0"),
            format!("pnpm update {q} --latest"),
            format!("pnpm update {q}"),
            format!("corepack pnpm update {q} --latest"),
        ],
        "npm" => vec![format!("npm install {q}@latest")],
        "yarn" => vec![
            format!("yarn up {q}@latest"),
            format!("yarn upgrade {q} --latest"),
        ],
        "bun" => vec![format!("bun update {q}"), format!("bun add {q}@latest")],
        _ => vec![],
    }
}

fn update_command(pm: &str, name: &str) -> Option<String> {
    update_commands(pm, name).into_iter().next()
}

fn manifest(dir: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(dir.join("package.json")).ok()?).ok()
}

fn confirm(title: &str, message: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(message)
        .set_buttons(rfd::MessageButtons::YesNo)
        .set_level(rfd::MessageLevel::Info)
        .show()
        == rfd::MessageDialogResult::Yes
}

fn run_update(command: &str, root: &Path) -> bool {
    let mut cmd = Command::new("cmd.exe");
    #[cfg(windows)]
    cmd.args(["/D", "/V:OFF", "/C"]).raw_arg(command);
    #[cfg(not(windows))]
    cmd.args(["/C", command]);
    cmd.current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    let Ok(mut child) = cmd.spawn() else {
        return false;
    };
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(200)),
            _ => {
                #[cfg(windows)]
                {
                    let _ = Command::new("taskkill")
                        .args(["/PID", &child.id().to_string(), "/T", "/F"])
                        .creation_flags(0x08000000)
                        .status();
                }
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

/// Check for updates on a background thread. The callback receives title, message and state.
pub fn check(progress: impl Fn(&str, &str, &str)) -> Result<(), String> {
    progress("检查更新", "正在检查更新…", "busy");
    let result = check_inner(&progress);
    if let Err(error) = &result {
        progress("检查更新失败", error, "error");
    }
    result
}

fn check_inner(progress: &impl Fn(&str, &str, &str)) -> Result<(), String> {
    let plugin = std::env::var_os("DSH_SHELL_PLUGIN_DIR")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from);
    let info = plugin.as_deref().and_then(manifest);
    let current = info
        .as_ref()
        .and_then(|v| v["version"].as_str())
        .unwrap_or(env!("CARGO_PKG_VERSION"));
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("dsh-clean-desktop-shell")
        .build()
        .map_err(|e| e.to_string())?;
    let data: Value = client
        .get(if plugin.is_some() { NPM } else { RELEASES })
        .header("Accept", "application/json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| format!("无法检查更新：{e}"))?;
    let latest = if plugin.is_some() {
        data["dist-tags"]["latest"].as_str()
    } else {
        data["tag_name"].as_str()
    }
    .ok_or("更新响应缺少版本号")?;
    if coerce_version(latest).is_none() || coerce_version(current).is_none() {
        return Err("无法解析版本号".into());
    }
    if !is_newer(latest, current) {
        progress("检查更新", "当前已是最新版本。", "ok");
        rfd::MessageDialog::new()
            .set_title("已是最新版本")
            .set_description(format!("当前版本 {current} 已是最新。"))
            .show();
        return Ok(());
    }
    progress("检查更新", "发现新版本。", "ok");
    if let Some(dir) = plugin {
        let name = info
            .as_ref()
            .and_then(|v| v["name"].as_str())
            .unwrap_or("dsh-clean-desktop-shell");
        // A package name from disk must not inject shell metacharacters.
        if !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"@/._-".contains(&c))
        {
            return Err("插件包名无效".into());
        }
        let root = dir
            .parent()
            .filter(|p| p.file_name().is_some_and(|n| n == "node_modules"))
            .and_then(Path::parent);
        let plan = root
            .filter(|r| r.join("package.json").is_file())
            .and_then(|r| package_manager(|f| r.join(f).exists()).map(|pm| (r, pm)));
        if let Some((root, pm)) = plan {
            let commands = update_commands(pm, name);
            let first = update_command(pm, name).unwrap_or_default();
            if confirm("发现新版本", &format!("当前版本 {current}，最新版本 {latest}。\n是否通过 {pm} 更新？\n目录：{}\n命令：{first}\n也可在 DSH 插件市场更新。", root.display())) {
                let mut success = false;
                for command in &commands {
                    progress("插件更新", &format!("正在执行：{command}"), "busy");
                    if run_update(command, root) { success = true; break; }
                }
                let installed = manifest(&dir).and_then(|v| v["version"].as_str().map(str::to_owned));
                if success && installed.as_deref().is_some_and(|v| v != current) {
                    report_update_success(progress);
                    rfd::MessageDialog::new()
                        .set_title("更新完成")
                        .set_description(UPDATE_SUCCESS)
                        .set_level(rfd::MessageLevel::Info)
                        .show();
                } else {
                    return Err(format!("更新未完成，请在目录 {} 手动执行 {first}，或通过 DSH 插件市场更新。", root.display()));
                }
            }
        } else {
            rfd::MessageDialog::new()
                .set_title("发现新版本")
                .set_description(format!(
                    "当前版本 {current}，最新版本 {latest}。请在 DSH 插件市场更新。"
                ))
                .show();
        }
    } else {
        let url = data["html_url"]
            .as_str()
            .filter(|s| s.starts_with("https://github.com/"))
            .unwrap_or(REPO);
        if confirm(
            "发现新版本",
            &format!("当前版本 {current}，最新版本 {latest}。是否前往 GitHub Releases 手动下载？"),
        ) {
            open::that(url).map_err(|e| format!("无法打开下载页面：{e}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successful_update_requires_exit_shell_before_restarting_web() {
        let output = std::cell::RefCell::new(None);
        report_update_success(&|title, message, state| {
            *output.borrow_mut() =
                Some((title.to_string(), message.to_string(), state.to_string()));
        });
        let (title, message, state) = output.into_inner().unwrap();
        assert_eq!(title, "插件更新");
        assert_eq!(state, "ok");
        assert!(message.contains("先退出桌面壳"));
        assert!(message.contains("再重启 dsh web"));
    }

    #[test]
    fn versions_are_coerced_like_npm_semver() {
        assert!(is_newer("v1.10.0-beta.1", "1.9.9"));
        assert!(!is_newer("1.2.3-beta.1", "1.2.3"));
        assert!(!is_newer("invalid", "1.2.3"));
    }

    #[test]
    fn package_manager_lockfile_precedence_matches_electron() {
        assert_eq!(
            package_manager(|f| f == "pnpm-lock.yaml" || f == "package-lock.json"),
            Some("pnpm")
        );
        assert_eq!(package_manager(|f| f == "bun.lock"), Some("bun"));
        assert_eq!(package_manager(|_| false), None);
    }

    #[test]
    fn package_manager_commands_match_electron() {
        assert_eq!(
            update_command("npm", "example"),
            Some("npm install \"example\"@latest".to_string())
        );
        assert_eq!(
            update_command("pnpm", "example"),
            Some("pnpm update \"example\" --latest --config.minimumReleaseAge=0".to_string())
        );
        assert_eq!(update_command("other", "example"), None);
    }
}
