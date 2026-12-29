use std::path::{Path, PathBuf};
const APP_PATHS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths";
const USER_CHOICE: &str =
    r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice";

pub fn known(id: &str) -> bool {
    SPECS.iter().any(|spec| spec.id == id)
}

pub struct Browser {
    pub id: &'static str,
    pub label: &'static str,
    pub exe: PathBuf,
    pub proxy: PathBuf,
    pub user_data: PathBuf,
}

struct Spec {
    id: &'static str,
    label: &'static str,
    exe: &'static str,
    proxy: &'static str,
    app_dir: &'static str,
    data_dir: &'static str,
    prog_id: &'static str,
}

const SPECS: &[Spec] = &[
    Spec {
        id: "chrome",
        label: "Google Chrome",
        exe: "chrome.exe",
        proxy: "chrome_proxy.exe",
        app_dir: "Google/Chrome/Application",
        data_dir: "Google/Chrome/User Data",
        prog_id: "ChromeHTML",
    },
    Spec {
        id: "edge",
        label: "Microsoft Edge",
        exe: "msedge.exe",
        proxy: "msedge_proxy.exe",
        app_dir: "Microsoft/Edge/Application",
        data_dir: "Microsoft/Edge/User Data",
        prog_id: "MSEdgeHTM",
    },
    Spec {
        id: "brave",
        label: "Brave",
        exe: "brave.exe",
        proxy: "brave_proxy.exe",
        app_dir: "BraveSoftware/Brave-Browser/Application",
        data_dir: "BraveSoftware/Brave-Browser/User Data",
        prog_id: "BraveHTML",
    },
    Spec {
        id: "vivaldi",
        label: "Vivaldi",
        exe: "vivaldi.exe",
        proxy: "vivaldi_proxy.exe",
        app_dir: "Vivaldi/Application",
        data_dir: "Vivaldi/User Data",
        prog_id: "VivaldiHTM",
    },
    Spec {
        id: "ego",
        label: "ego lite",
        exe: "ego.exe",
        proxy: "chrome_proxy.exe",
        app_dir: "Citro Labs/ego lite/Application",
        data_dir: "Citro Labs/ego lite/User Data",
        prog_id: "egoHTML",
    },
];

fn discover(roots: &[PathBuf], local: &Path, registered: &[(&str, PathBuf)]) -> Vec<Browser> {
    SPECS
        .iter()
        .filter_map(|spec| {
            let candidate = registered
                .iter()
                .filter(|(id, _)| *id == spec.id)
                .map(|(_, path)| path.clone())
                .chain(
                    roots
                        .iter()
                        .map(|root| root.join(spec.app_dir).join(spec.exe)),
                )
                .chain(std::iter::once(local.join(spec.app_dir).join(spec.exe)))
                .find(|path| {
                    path.is_absolute()
                        && path.is_file()
                        && path
                            .file_name()
                            .map(|n| n.to_string_lossy().eq_ignore_ascii_case(spec.exe))
                            .unwrap_or(false)
                })?;
            Some(Browser {
                id: spec.id,
                label: spec.label,
                proxy: candidate.with_file_name(spec.proxy),
                exe: candidate,
                user_data: local.join(spec.data_dir),
            })
        })
        .collect()
}

pub fn installed() -> Vec<Browser> {
    let roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)"]
        .iter()
        .filter_map(std::env::var_os)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .collect();
    let Some(local) = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    let mut registered = Vec::new();
    for spec in SPECS {
        let key = format!(r"{APP_PATHS}\{}", spec.exe);
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            if let Some(value) = registry_string(root, &key, None) {
                registered.push((spec.id, PathBuf::from(value.trim().trim_matches('"'))));
            }
        }
    }
    discover(&roots, &local, &registered)
}

fn browser_for_prog_id(prog_id: &str) -> Option<&'static str> {
    SPECS
        .iter()
        .find(|spec| {
            let value = prog_id.to_ascii_lowercase();
            let prefix = spec.prog_id.to_ascii_lowercase();
            value == prefix
                || value
                    .strip_prefix(&prefix)
                    .map(|suffix| suffix.starts_with('.'))
                    .unwrap_or(false)
        })
        .map(|spec| spec.id)
}

pub fn system_default(browsers: &[Browser]) -> Option<&Browser> {
    let prog_id = registry_string(HKEY_CURRENT_USER, USER_CHOICE, Some("ProgId"))?;
    let id = browser_for_prog_id(&prog_id)?;
    browsers.iter().find(|browser| browser.id == id)
}

use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
};

fn registry_string(root: HKEY, key: &str, value: Option<&str>) -> Option<String> {
    let key: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let name: Option<Vec<u16>> = value.map(|v| v.encode_utf16().chain(Some(0)).collect());
    let name_ptr = name.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());
    let mut bytes = 0u32;
    unsafe {
        if RegGetValueW(
            root,
            key.as_ptr(),
            name_ptr,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        ) != 0
            || bytes < 2
            || bytes % 2 != 0
        {
            return None;
        }
        let mut buffer = vec![0u16; (bytes / 2) as usize];
        if RegGetValueW(
            root,
            key.as_ptr(),
            name_ptr,
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        ) != 0
        {
            return None;
        }
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16(&buffer[..end])
            .ok()
            .filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn discovers_only_installed_browsers_and_deduplicates() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../.dsh-tmp")
            .join(format!(
                "browser-test-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        let program = root.join("Program Files");
        let local = root.join("Local");
        let chrome = program.join("Google/Chrome/Application/chrome.exe");
        let ego = program.join("Citro Labs/ego lite/Application/ego.exe");
        for exe in [&chrome, &ego] {
            fs::create_dir_all(exe.parent().unwrap()).unwrap();
            fs::write(exe, []).unwrap();
        }
        let browsers = discover(&[program.clone(), program], &local, &[]);
        assert_eq!(
            browsers.iter().map(|b| b.id).collect::<Vec<_>>(),
            ["chrome", "ego"]
        );
        assert_eq!(browsers[0].exe, chrome);
        assert_eq!(browsers[1].proxy, ego.with_file_name("chrome_proxy.exe"));
        assert_eq!(
            browsers[1].user_data,
            local.join("Citro Labs/ego lite/User Data")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prog_id_matching_is_case_insensitive_and_requires_a_known_id() {
        assert_eq!(USER_CHOICE.split(char::from(92)).count(), 8);
        assert_eq!(APP_PATHS.split(char::from(92)).count(), 5);
        assert_eq!(browser_for_prog_id("ChromeHTML.ABC"), Some("chrome"));
        assert_eq!(browser_for_prog_id("MSEdgeHTM"), Some("edge"));
        assert_eq!(browser_for_prog_id("ChromeHTMLFake"), None);
    }

    #[test]
    fn registry_candidates_must_exist_and_match_their_browser() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../.dsh-tmp")
            .join(format!(
                "browser-reg-{}",
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
        fs::create_dir_all(&root).unwrap();
        let exe = root.join("brave.exe");
        fs::write(&exe, []).unwrap();
        let browsers = discover(
            &[],
            &root,
            &[("brave", exe.clone()), ("edge", root.join("missing.exe"))],
        );
        assert_eq!(browsers.len(), 1);
        assert_eq!(browsers[0].exe, exe);
        fs::remove_dir_all(root).unwrap();
    }
}
