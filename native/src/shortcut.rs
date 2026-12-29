use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile, IPersistStream,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, IShellLinkW, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
};

const DESCRIPTION: &str = "DeepSeek Harness desktop shortcut (dsh-clean-desktop-shell)";
const NAME: &str = "DeepSeek Harness.lnk";

#[derive(Debug, PartialEq)]
pub enum Status {
    Missing,
    Owned,
    Conflict,
}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}
fn from_wide(buf: &[u16]) -> OsString {
    OsString::from_wide(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}

struct Apartment(bool);
impl Apartment {
    fn new() -> Result<Self, String> {
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if result.is_ok() {
            Ok(Self(true))
        } else if result.0 as u32 == 0x80010106 {
            Ok(Self(false))
        } else {
            Err(format!("COM 初始化失败：{result:?}"))
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

fn known_folder(id: &windows::core::GUID) -> Result<PathBuf, String> {
    let _apartment = Apartment::new()?;
    let ptr = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.map_err(error)?;
    let path = unsafe { ptr.to_string() }.map_err(error);
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    path.map(PathBuf::from)
}

fn desktop_link() -> Result<PathBuf, String> {
    Ok(known_folder(&FOLDERID_Desktop)?.join(NAME))
}

pub fn status(launcher: &Path) -> Result<Status, String> {
    status_at(&desktop_link()?, launcher)
}
pub fn create(launcher: &Path) -> Result<(), String> {
    create_at(&desktop_link()?, launcher)
}
pub fn remove(launcher: &Path) -> Result<(), String> {
    remove_at(&desktop_link()?, launcher)
}

struct LinkDetails {
    target: PathBuf,
    description: String,
    app_id: Option<String>,
    arguments: String,
    #[cfg(test)]
    icon: PathBuf,
    #[cfg(test)]
    icon_index: i32,
    #[cfg(test)]
    working_directory: PathBuf,
}

fn read_link(file: &fs::File) -> Result<LinkDetails, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    file.take(1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    let _apartment = Apartment::new()?;
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        let stream =
            windows::Win32::UI::Shell::SHCreateMemStream(Some(&bytes)).ok_or("无法读取快捷方式")?;
        let persist: IPersistStream = link.cast().map_err(error)?;
        persist.Load(&stream).map_err(error)?;
        let mut target = vec![0u16; 32768];
        link.GetPath(&mut target, std::ptr::null_mut(), 4)
            .map_err(error)?;
        let mut description = vec![0u16; 32768];
        link.GetDescription(&mut description).map_err(error)?;
        let mut arguments = vec![0u16; 32768];
        link.GetArguments(&mut arguments).map_err(error)?;
        #[cfg(test)]
        let mut icon = vec![0u16; 32768];
        #[cfg(test)]
        let mut icon_index = 0;
        #[cfg(test)]
        link.GetIconLocation(&mut icon, &mut icon_index)
            .map_err(error)?;
        #[cfg(test)]
        let mut working_directory = vec![0u16; 32768];
        #[cfg(test)]
        link.GetWorkingDirectory(&mut working_directory)
            .map_err(error)?;
        Ok(LinkDetails {
            target: PathBuf::from(from_wide(&target)),
            description: from_wide(&description).to_string_lossy().into_owned(),
            app_id: link
                .cast::<PropertyStore>()
                .ok()
                .and_then(|store| app_identity(&store)),
            arguments: from_wide(&arguments).to_string_lossy().into_owned(),
            #[cfg(test)]
            icon: PathBuf::from(from_wide(&icon)),
            #[cfg(test)]
            icon_index,
            #[cfg(test)]
            working_directory: PathBuf::from(from_wide(&working_directory)),
        })
    }
}

type PropertyStore = windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

fn app_identity(store: &PropertyStore) -> Option<String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToString};
    unsafe {
        let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let mut text = [0u16; 256];
        let result = PropVariantToString(&value, &mut text);
        let _ = PropVariantClear(&mut value);
        result.ok()?;
        from_wide(&text)
            .into_string()
            .ok()
            .filter(|s| !s.is_empty())
    }
}

pub fn window_app_id(hwnd: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::UI::Shell::PropertiesSystem::SHGetPropertyStoreForWindow;
    let _apartment = Apartment::new().ok()?;
    let store: PropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }.ok()?;
    app_identity(&store)
}

fn web_profile(proxy: &Path, target: &Path, args: &str, app_id: &str) -> Option<String> {
    if !proxy.as_os_str().eq_ignore_ascii_case(target.as_os_str()) {
        return None;
    }
    let raw = args
        .trim()
        .strip_prefix("--profile-directory=")?
        .strip_suffix(&format!(" --app-id={app_id}"))?;
    let name = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let numbered = name
        .strip_prefix("Profile ")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (name == "Default" || numbered).then(|| name.to_owned())
}

pub struct WebApp {
    pub profile: String,
    pub identity: String,
}

// Read Start Menu metadata only. Never execute the shortcut or its raw arguments.
pub fn registered_app(proxy: &Path, app_id: &str) -> Option<WebApp> {
    use windows::Win32::UI::Shell::FOLDERID_Programs;
    let root = known_folder(&FOLDERID_Programs).ok()?;
    let mut folders = vec![root.clone()];
    folders.extend(
        fs::read_dir(&root)
            .ok()?
            .flatten()
            .filter(|f| f.file_type().is_ok_and(|t| t.is_dir()))
            .map(|f| f.path()),
    );
    folders.sort();
    folders.into_iter().find_map(|folder| {
        let link = read_link(&fs::File::open(folder.join(NAME)).ok()?).ok()?;
        let profile = web_profile(proxy, &link.target, &link.arguments, app_id)?;
        Some(WebApp {
            profile,
            identity: link.app_id?,
        })
    })
}

fn inspect_link(path: &Path, launcher: &Path, remove: bool) -> Result<Status, String> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows::Win32::{Foundation::HANDLE, Storage::FileSystem::*};
    let mut options = fs::OpenOptions::new();
    options
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0);
    if remove {
        options
            .access_mode(FILE_GENERIC_READ.0 | DELETE.0)
            .share_mode(FILE_SHARE_READ.0);
    }
    let file = match options.open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Status::Missing),
        Err(e) => return Err(error(e)),
        Ok(file) => file,
    };
    let meta = file.metadata().map_err(error)?;
    if !meta.is_file()
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
        || meta.len() > 1024 * 1024
    {
        return Ok(Status::Conflict);
    }
    let Ok(details) = read_link(&file) else {
        return Ok(Status::Conflict);
    };
    if details.description != DESCRIPTION
        || !details
            .target
            .as_os_str()
            .eq_ignore_ascii_case(launcher.as_os_str())
    {
        return Ok(Status::Conflict);
    }
    if remove {
        // Delete by the same locked handle whose contents established ownership.
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        unsafe {
            SetFileInformationByHandle(
                HANDLE(file.as_raw_handle()),
                FileDispositionInfo,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            )
        }
        .map_err(error)?;
    }
    Ok(Status::Owned)
}

fn status_at(path: &Path, launcher: &Path) -> Result<Status, String> {
    inspect_link(path, launcher, false)
}

struct TemporaryLink(PathBuf);
impl Drop for TemporaryLink {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn create_at(path: &Path, launcher: &Path) -> Result<(), String> {
    let initial = status_at(path, launcher)?;
    if initial == Status::Conflict {
        return Err("同名快捷方式不属于本插件".into());
    }
    let _apartment = Apartment::new()?;
    let working = launcher.parent().ok_or("启动器没有父目录")?;
    let parent = path.parent().ok_or("快捷方式没有父目录")?;
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let temp = loop {
        let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let candidate = parent.join(format!(".dsh-shortcut-{}-{id}.lnk", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => break TemporaryLink(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(error(e)),
        }
    };
    let target = wide(launcher.as_os_str());
    let directory = wide(working.as_os_str());
    let arguments = wide(std::ffi::OsStr::new("--launch"));
    let description = wide(std::ffi::OsStr::new(DESCRIPTION));
    let temporary_path = wide(temp.0.as_os_str());
    unsafe {
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(error)?;
        link.SetPath(PCWSTR(target.as_ptr())).map_err(error)?;
        link.SetArguments(PCWSTR(arguments.as_ptr()))
            .map_err(error)?;
        link.SetDescription(PCWSTR(description.as_ptr()))
            .map_err(error)?;
        link.SetIconLocation(PCWSTR(target.as_ptr()), 0)
            .map_err(error)?;
        link.SetWorkingDirectory(PCWSTR(directory.as_ptr()))
            .map_err(error)?;
        let persist: IPersistFile = link.cast().map_err(error)?;
        persist
            .Save(PCWSTR(temporary_path.as_ptr()), true)
            .map_err(error)?;
    }
    if initial == Status::Owned {
        remove_at(path, launcher)?;
    }
    // MoveFileW never replaces a file that appeared during creation or repair.
    let destination = wide(path.as_os_str());
    unsafe {
        windows::Win32::Storage::FileSystem::MoveFileW(
            PCWSTR(temporary_path.as_ptr()),
            PCWSTR(destination.as_ptr()),
        )
    }
    .map_err(error)
}

fn remove_at(path: &Path, launcher: &Path) -> Result<(), String> {
    match inspect_link(path, launcher, true)? {
        Status::Missing | Status::Owned => Ok(()),
        Status::Conflict => Err("同名快捷方式不属于本插件".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::System::Com::STGM_READ;

    #[test]
    fn only_accepts_the_selected_browser_and_exact_registered_app() {
        let proxy = Path::new("C:/ego/chrome_proxy.exe");
        let args = r#" --profile-directory="Profile 2" --app-id=abc"#;
        assert_eq!(
            web_profile(proxy, proxy, args, "abc").as_deref(),
            Some("Profile 2")
        );
        assert_eq!(
            web_profile(proxy, Path::new("C:/chrome/chrome_proxy.exe"), args, "abc"),
            None
        );
        assert_eq!(web_profile(proxy, proxy, args, "other"), None);
        for bad in ["../Profile 2", "Profile 2 --flag", "", "Profile 2/child"] {
            let args = format!("--profile-directory={bad} --app-id=abc");
            assert_eq!(web_profile(proxy, proxy, &args, "abc"), None);
        }
        assert_eq!(
            web_profile(
                proxy,
                proxy,
                "--profile-directory=Default --app-id=abc",
                "abc"
            )
            .as_deref(),
            Some("Default")
        );
    }

    struct Fixture {
        root: std::path::PathBuf,
        launcher: std::path::PathBuf,
        link: std::path::PathBuf,
    }
    impl Fixture {
        fn new() -> Self {
            let id = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .parent()
                .unwrap()
                .join(".dsh-tmp")
                .join(format!("桌面 shortcut-{}-{id}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            let launcher = root.join("launcher.exe");
            fs::write(&launcher, b"fixture").unwrap();
            let link = root.join("DeepSeek Harness.lnk");
            Self {
                root,
                launcher,
                link,
            }
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn creates_repairs_and_removes_owned_link() {
        let f = Fixture::new();
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Missing);
        create_at(&f.link, &f.launcher).unwrap();
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Owned);
        let details = read_link(&fs::File::open(&f.link).unwrap()).unwrap();
        assert_eq!(details.target, f.launcher);
        assert_eq!(details.arguments, "--launch");
        assert_eq!(details.icon, f.launcher);
        assert_eq!(details.icon_index, 0);
        assert_eq!(details.working_directory, f.root);
        {
            let _apartment = Apartment::new().unwrap();
            unsafe {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                let persist: IPersistFile = link.cast().unwrap();
                let path = wide(f.link.as_os_str());
                persist.Load(PCWSTR(path.as_ptr()), STGM_READ).unwrap();
                let changed = wide(std::ffi::OsStr::new("--changed"));
                link.SetArguments(PCWSTR(changed.as_ptr())).unwrap();
                persist.Save(PCWSTR(path.as_ptr()), true).unwrap();
            }
        }
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Owned);
        create_at(&f.link, &f.launcher).unwrap();
        assert_eq!(
            read_link(&fs::File::open(&f.link).unwrap())
                .unwrap()
                .arguments,
            "--launch"
        );
        remove_at(&f.link, &f.launcher).unwrap();
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Missing);
        remove_at(&f.link, &f.launcher).unwrap();
    }

    #[test]
    fn replacement_before_removal_is_not_deleted() {
        let f = Fixture::new();
        create_at(&f.link, &f.launcher).unwrap();
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Owned);
        fs::write(&f.link, b"replacement").unwrap();
        assert!(remove_at(&f.link, &f.launcher).is_err());
        assert_eq!(fs::read(&f.link).unwrap(), b"replacement");
    }
    #[test]
    fn protects_corrupt_same_name_file() {
        let f = Fixture::new();
        fs::write(&f.link, b"not a shortcut").unwrap();
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Conflict);
        assert!(create_at(&f.link, &f.launcher).is_err());
        assert!(remove_at(&f.link, &f.launcher).is_err());
        assert_eq!(fs::read(&f.link).unwrap(), b"not a shortcut");
    }

    #[test]
    fn protects_link_owned_by_another_launcher() {
        let f = Fixture::new();
        let other = f.root.join("other.exe");
        create_at(&f.link, &other).unwrap();
        let before = fs::read(&f.link).unwrap();
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Conflict);
        assert!(create_at(&f.link, &f.launcher).is_err());
        assert!(remove_at(&f.link, &f.launcher).is_err());
        assert_eq!(fs::read(&f.link).unwrap(), before);
    }

    #[test]
    fn protects_symlink_even_when_it_points_to_owned_link() {
        let f = Fixture::new();
        let owned = f.root.join("owned.lnk");
        create_at(&owned, &f.launcher).unwrap();
        if std::os::windows::fs::symlink_file(&owned, &f.link).is_err() {
            return;
        }
        assert_eq!(status_at(&f.link, &f.launcher).unwrap(), Status::Conflict);
        assert!(create_at(&f.link, &f.launcher).is_err());
        assert!(remove_at(&f.link, &f.launcher).is_err());
        assert!(owned.exists());
    }
}
