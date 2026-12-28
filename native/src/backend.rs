use serde_json::{json, Value};
use std::{
    env,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{mpsc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

const LOCAL: &str = "http://127.0.0.1:3080";
const PORT: u16 = 3080;
struct State {
    status: &'static str,
    error: Option<String>,
    child: Option<Child>,
    url: Option<String>,
    last_line: String,
}
fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(State {
            status: "stopped",
            error: None,
            child: None,
            url: None,
            last_line: String::new(),
        })
    })
}
pub fn last_line() -> String {
    state().lock().unwrap().last_line.clone()
}
fn safe_line(line: &str) -> String {
    let mut plain = String::new();
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else if !ch.is_control() {
            plain.push(ch);
        }
    }
    let plain = plain.trim();
    if plain.to_ascii_lowercase().contains("token")
        || (plain.contains("http") && plain.contains('?'))
    {
        if let Some(pos) = plain.find("http://").or_else(|| plain.find("https://")) {
            return format!("{}[地址已隐藏]", &plain[..pos]);
        }
        return "[敏感信息已隐藏]".into();
    }
    plain.chars().take(200).collect()
}
fn safe_cmd_path(path: &Path) -> bool {
    !path
        .to_string_lossy()
        .chars()
        .any(|c| matches!(c, '%' | '!' | '"' | '\r' | '\n'))
}
fn operation() -> &'static Mutex<()> {
    static OP: OnceLock<Mutex<()>> = OnceLock::new();
    OP.get_or_init(|| Mutex::new(()))
}
fn set_status(status: &'static str, error: Option<String>) {
    let mut s = state().lock().unwrap();
    s.status = status;
    s.error = error;
}
pub fn status() -> Value {
    let mut s = state().lock().unwrap();
    if let Some(child) = s.child.as_mut() {
        if matches!(child.try_wait(), Ok(Some(_))) {
            s.child = None;
            s.url = None;
            s.status = "stopped";
        }
    }
    json!({"status": s.status, "pid": s.child.as_ref().map(Child::id), "error": s.error})
}
fn target(config: &Value) -> &str {
    config
        .get("targetUrl")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(LOCAL)
}
fn is_local(config: &Value) -> bool {
    match (
        reqwest::Url::parse(target(config)),
        reqwest::Url::parse(LOCAL),
    ) {
        (Ok(a), Ok(b)) => a.origin() == b.origin(),
        _ => false,
    }
}
#[derive(PartialEq)]
enum Health {
    Ok,
    Unauthenticated,
    Unhealthy,
    Down,
    Timeout,
}
fn probe(url: &str, timeout: u64) -> Health {
    let client = match reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(timeout))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Health::Down,
    };
    match client.get(url).send() {
        Ok(r) if r.status().as_u16() == 401 || r.status().as_u16() == 403 => {
            Health::Unauthenticated
        }
        Ok(r) if r.status().is_server_error() => Health::Unhealthy,
        Ok(_) => Health::Ok,
        Err(e) if e.is_timeout() => Health::Timeout,
        Err(_) => Health::Down,
    }
}
fn alive(url: &str, timeout: u64) -> bool {
    matches!(
        probe(url, timeout),
        Health::Ok | Health::Unauthenticated | Health::Timeout
    )
}
fn parse_ready_url(text: &str, port: u16) -> Option<String> {
    let prefix = "http://127.0.0.1:";
    if let Some(pos) = text.find("dsh web:") {
        let line = text[pos..].split_once('\n')?.0;
        let rest = line.strip_prefix("dsh web:")?.trim_start();
        if !rest.starts_with(prefix) {
            return None;
        }
        let url = rest.split(|c: char| c.is_whitespace() || c == ')').next()?;
        let parsed = reqwest::Url::parse(url).ok()?;
        return if parsed.port().is_some()
            && parsed.host_str() == Some("127.0.0.1")
            && parsed.username().is_empty()
        {
            Some(url.to_owned())
        } else {
            None
        };
    }
    let needle = format!("{}{}", prefix, port);
    for (pos, _) in text.match_indices(&needle) {
        let rest = &text[pos + needle.len()..];
        if rest.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let suffix = if rest.starts_with('/') {
            rest.split(|c: char| c.is_whitespace() || c == ')' || c == '"' || c == '\'')
                .next()
                .unwrap_or("")
        } else {
            ""
        };
        return Some(format!("{}{}", needle, suffix));
    }
    None
}
fn find_in_folder(folder: &Path) -> Option<PathBuf> {
    ["dsh.cmd", "dsh", "bin/dsh.cmd", "node_modules/.bin/dsh.cmd"]
        .iter()
        .map(|p| folder.join(p))
        .find(|p| p.exists())
}
pub fn valid_folder(folder: &Path) -> bool {
    find_in_folder(folder).is_some()
}
fn command_path() -> Option<PathBuf> {
    let mut cmd = Command::new(if cfg!(windows) { "where" } else { "which" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let output = cmd.arg("dsh").output().ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(PathBuf::from)
}
fn candidates() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = env::var_os("DSH_BACKEND_DIR") {
        let dir = PathBuf::from(dir);
        paths.push(dir.join("dsh.cmd"));
        paths.push(dir.join("dsh"));
    }
    if cfg!(windows) {
        if let Some(appdata) = env::var_os("APPDATA") {
            paths.push(PathBuf::from(appdata).join("npm/dsh.cmd"));
        } else if let Some(home) = env::var_os("USERPROFILE") {
            paths.push(PathBuf::from(home).join("AppData/Roaming/npm/dsh.cmd"));
        }
    } else {
        paths.push(PathBuf::from("/usr/local/bin/dsh"));
        if let Some(home) = env::var_os("HOME") {
            paths.push(PathBuf::from(home).join(".local/bin/dsh"));
        }
    }
    paths
}
pub fn detect_folder() -> Option<PathBuf> {
    candidates()
        .into_iter()
        .find(|p| p.exists())
        .or_else(command_path)
        .and_then(|p| p.parent().map(Path::to_path_buf))
}
fn resolve(config: &Value) -> Option<PathBuf> {
    config
        .get("backendPath")
        .and_then(Value::as_str)
        .and_then(|p| find_in_folder(Path::new(p)))
        .or_else(|| candidates().into_iter().find(|p| p.exists()))
        .or_else(command_path)
}
fn kill_tree(pid: u32) -> bool {
    let result = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F", "/T"])
            .output()
    } else {
        Command::new("kill").args(["-9", &pid.to_string()]).output()
    };
    result.map(|o| o.status.success()).unwrap_or(false)
}
// Hold the process handle while checking the command line, creation time, and
// listening PID. Kill only that verified process, never its process tree.
const EXTERNAL_STOP_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
try {
  $listeners = @(Get-NetTCPConnection -State Listen -LocalPort 3080 -ErrorAction Stop)
  $ids = @($listeners | ForEach-Object { [uint32]$_.OwningProcess } | Sort-Object -Unique)
  if ($ids.Count -ne 1 -or $ids[0] -eq 0) { throw 'unverified listener' }
  $pidToCheck = $ids[0]
  $p = Get-Process -Id $pidToCheck -ErrorAction Stop
  $held = $p.Handle
  if ($held -eq [IntPtr]::Zero -or $p.HasExited) { throw 'process unavailable' }
  $started = $p.StartTime.ToUniversalTime()
  $info = Get-CimInstance Win32_Process -Filter "ProcessId = $pidToCheck" -ErrorAction Stop
  if ($null -eq $info -or [uint32]$info.ProcessId -ne $pidToCheck -or $info.Name -ine 'node.exe' -or $null -eq $info.CreationDate) { throw 'unverified process' }
  if ([Math]::Abs(($info.CreationDate.ToUniversalTime() - $started).TotalSeconds) -gt 1) { throw 'process changed' }
  $pattern = '^\s*(?:"[^"]*\\node(?:\.exe)?"|(?:[^\s"]*\\)?node(?:\.exe)?)\s+(?:"[^"]*[\\/]node_modules[\\/]@deepseek-ai[\\/]dsh[\\/]lib[\\/]bin\.js"|[^\s"]*[\\/]node_modules[\\/]@deepseek-ai[\\/]dsh[\\/]lib[\\/]bin\.js)\s+web(?:\s|$)'
  if ($null -eq $info.CommandLine -or $info.CommandLine -notmatch $pattern) { throw 'unverified command' }
  $again = @(Get-NetTCPConnection -State Listen -LocalPort 3080 -ErrorAction Stop | ForEach-Object { [uint32]$_.OwningProcess } | Sort-Object -Unique)
  if ($again.Count -ne 1 -or $again[0] -ne $pidToCheck -or $p.HasExited) { throw 'listener changed' }
  $p.Kill()
  if (-not $p.WaitForExit(3000)) { throw 'process did not exit' }
  $p.Dispose()
  Write-Output 'DSH_STOPPED'
} catch { Write-Output 'DSH_UNVERIFIED'; exit 1 }
"#;
fn external_stop_result(success: bool, output: &str) -> Result<(), String> {
    if success && output.trim() == "DSH_STOPPED" {
        Ok(())
    } else {
        Err("端口被外部进程占用，无法安全验证或停止 DSH；请手动确认后重试。".into())
    }
}
fn stop_external() -> Result<(), String> {
    if port_free() {
        return Ok(());
    }
    if !cfg!(windows) {
        return external_stop_result(false, "");
    }
    let mut command = Command::new("powershell.exe");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        EXTERNAL_STOP_SCRIPT,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command
        .output()
        .map_err(|_| "无法验证外部后端进程".to_string())?;
    external_stop_result(
        output.status.success(),
        &String::from_utf8_lossy(&output.stdout),
    )?;
    if !port_free() {
        return Err("后端停止后端口仍被占用".into());
    }
    Ok(())
}
fn port_free() -> bool {
    fn occupied() -> bool {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], PORT));
        match std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(500)) {
            Ok(_) => true,
            Err(e) => e.kind() != std::io::ErrorKind::ConnectionRefused,
        }
    }
    for _ in 0..12 {
        if !occupied() {
            return true;
        }
        thread::sleep(Duration::from_millis(500));
    }
    !occupied()
}
fn wait_exit(child: &mut Child) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}
fn stop() -> Result<(), String> {
    let child = {
        let mut s = state().lock().unwrap();
        s.url = None;
        s.status = "stopped";
        s.error = None;
        s.child.take()
    };
    if let Some(mut child) = child {
        if !matches!(child.try_wait(), Ok(Some(_))) && !kill_tree(child.id()) {
            let error = "无法终止后端进程".to_string();
            let mut s = state().lock().unwrap();
            s.child = Some(child);
            s.status = "error";
            s.error = Some(error.clone());
            return Err(error);
        }
        if !wait_exit(&mut child) {
            let error = "后端进程未能及时退出".to_string();
            let mut s = state().lock().unwrap();
            s.child = Some(child);
            s.status = "error";
            s.error = Some(error.clone());
            return Err(error);
        }
        if !port_free() {
            return Err("后端停止后端口仍被占用".into());
        }
    } else if let Err(error) = stop_external() {
        set_status("error", Some(error.clone()));
        return Err(error);
    }
    Ok(())
}
fn start(config: &Value) -> Result<(), String> {
    if matches!(probe(LOCAL, 3000), Health::Ok | Health::Unauthenticated) {
        set_status("running", None);
        return Ok(());
    }
    let cmd = match resolve(config) {
        Some(c) => c,
        None => {
            let e =
                "未找到 dsh 后端。请在托盘「设置后端文件夹」中指定 dsh CLI 所在目录。".to_string();
            set_status("error", Some(e.clone()));
            return Err(e);
        }
    };
    set_status("starting", None);
    for attempt in 0..2 {
        if !port_free() {
            let e = format!("端口 {} 仍被占用，已停止启动，避免起第二个后端实例。", PORT);
            set_status("error", Some(e.clone()));
            return Err(e);
        }
        let result = spawn_wait(&cmd);
        let child_remains = state().lock().unwrap().child.is_some();
        match result {
            Ok(()) => return Ok(()),
            Err(e) if attempt == 1 || child_remains => {
                set_status("error", Some(e.clone()));
                return Err(e);
            }
            Err(_) => {}
        }
    }
    unreachable!()
}
fn spawn_wait(cmd: &Path) -> Result<(), String> {
    let is_cmd = cmd
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("cmd") || s.eq_ignore_ascii_case("bat"))
        .unwrap_or(false);
    if is_cmd && !safe_cmd_path(cmd) {
        return Err("后端路径含有无法安全传递给命令解释器的字符".into());
    }
    #[cfg(windows)]
    let mut command = if is_cmd {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd.exe");
        c.args(["/D", "/V:OFF", "/S", "/C"])
            .raw_arg(format!("\"\"{}\" web --no-open\"", cmd.display()));
        c
    } else {
        let mut c = Command::new(cmd);
        c.args(["web", "--no-open"]);
        c
    };
    #[cfg(not(windows))]
    let mut command = {
        let mut c = Command::new(cmd);
        c.args(["web", "--no-open"]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    state().lock().unwrap().last_line.clear();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("后端启动失败：{}", e))?;
    let (tx, rx) = mpsc::channel();
    fn collect<R: Read + Send + 'static>(reader: R, tx: mpsc::Sender<String>) {
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        let safe = safe_line(&line);
                        if !safe.is_empty() {
                            state().lock().unwrap().last_line = safe;
                        }
                        let _ = tx.send(line);
                    }
                }
            }
        });
    }
    if let Some(out) = child.stdout.take() {
        collect(out, tx.clone());
    }
    if let Some(err) = child.stderr.take() {
        collect(err, tx);
    }
    let pid = child.id();
    state().lock().unwrap().child = Some(child);
    let deadline = Instant::now() + Duration::from_secs(45);
    while Instant::now() < deadline {
        if let Ok(line) = rx.recv_timeout(Duration::from_millis(200)) {
            if let Some(url) = parse_ready_url(&line, PORT) {
                let mut s = state().lock().unwrap();
                s.url = Some(url);
                s.status = "running";
                s.error = None;
                return Ok(());
            }
        }
        let mut s = state().lock().unwrap();
        if let Some(child) = s.child.as_mut() {
            if let Ok(Some(code)) = child.try_wait() {
                s.child = None;
                return Err(format!("dsh 后端异常退出 ({})", code));
            }
        } else {
            return Err("后端启动已取消".into());
        }
    }
    if alive(LOCAL, 1500) {
        set_status("running", None);
        return Ok(());
    }
    if !kill_tree(pid) {
        return Err("后端启动超时且无法终止进程".into());
    }
    let mut child = state().lock().unwrap().child.take();
    if let Some(ref mut c) = child {
        if !wait_exit(c) {
            state().lock().unwrap().child = child;
            return Err("后端启动超时且进程未退出".into());
        }
    }
    Err("dsh 后端启动超时（45s）".into())
}
pub fn action(action: &str, config: &Value) -> Result<(), String> {
    let _guard = operation().lock().unwrap();
    if !is_local(config) {
        return Ok(());
    }
    match action {
        "start" => start(config),
        "stop" => stop(),
        "restart" => {
            stop()?;
            start(config)
        }
        "detect" => {
            let up = alive(LOCAL, 3000);
            set_status(if up { "running" } else { "stopped" }, None);
            Ok(())
        }
        _ => Err(format!("未知后端操作：{}", action)),
    }
}
pub fn open_url(config: &Value) -> String {
    if !is_local(config) {
        return target(config).to_owned();
    }
    if state().lock().unwrap().url.is_none() {
        let _ = action("start", config);
    }
    state()
        .lock()
        .unwrap()
        .url
        .clone()
        .unwrap_or_else(|| target(config).to_owned())
}

#[derive(Debug, PartialEq)]
enum LaunchProbe {
    Verified,
    Down,
    Unknown,
}
fn is_dsh_page(status: u16, content_type: &str, body: &str) -> bool {
    let html = content_type.to_ascii_lowercase().starts_with("text/html");
    match status {
        200 => html && body.contains("__DSH_BOOT__"),
        401 if html => body.contains("dsh-device-pairing") && body.contains("token-form"),
        401 => body.trim() == "dsh web authentication required; reopen the URL printed by dsh web.",
        _ => false,
    }
}
fn available(port: u16) -> bool {
    // A refused loopback connection can take seconds on Windows. A short TCP timeout
    // cannot distinguish a closed port from a busy server. Drop the probe before spawn.
    std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).is_ok()
}
fn launch_probe(url: &str) -> LaunchProbe {
    // Never send a cached login link to a possibly reassigned port.
    let Ok(mut endpoint) = reqwest::Url::parse(url) else {
        return LaunchProbe::Unknown;
    };
    let Some(port) = endpoint.port_or_known_default() else {
        return LaunchProbe::Unknown;
    };
    if available(port) {
        return LaunchProbe::Down;
    }
    endpoint.set_query(None);
    endpoint.set_fragment(None);
    endpoint.set_path("/");
    let client = match reqwest::blocking::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_millis(3000))
        .build()
    {
        Ok(client) => client,
        Err(_) => return LaunchProbe::Unknown,
    };
    match client.get(endpoint).send() {
        Ok(response) => {
            let status = response.status().as_u16();
            let content_type = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("")
                .to_owned();
            let mut body = String::new();
            let page = response.take(1024 * 1024).read_to_string(&mut body).is_ok()
                && is_dsh_page(status, &content_type, &body);
            if page {
                LaunchProbe::Verified
            } else {
                LaunchProbe::Unknown
            }
        }
        Err(_) => LaunchProbe::Unknown,
    }
}
pub fn launch_url(config: &Value) -> Result<String, String> {
    if !is_local(config) {
        return Ok(target(config).to_owned());
    }
    let _guard = operation().lock().unwrap();
    status(); // Drop an exited child and its stale login URL before probing.
    let saved_url = state().lock().unwrap().url.clone();
    let url = saved_url.as_deref().unwrap_or(LOCAL);
    match launch_probe(url) {
        LaunchProbe::Verified => {
            set_status("running", None);
            Ok(saved_url.unwrap_or_else(|| target(config).to_owned()))
        }
        LaunchProbe::Unknown => Err("无法确认本地服务是 DSH，已取消打开。".into()),
        LaunchProbe::Down => {
            {
                let mut s = state().lock().unwrap();
                s.url = None;
                if let Some(child) = s.child.as_mut() {
                    if !matches!(child.try_wait(), Ok(Some(_))) {
                        return Err("后端进程状态不明，已取消启动。".into());
                    }
                }
                s.child = None;
            }
            if !available(PORT) {
                return Err("端口被占用，已取消启动。".into());
            }
            let cmd = resolve(config).ok_or_else(|| {
                "未找到 dsh 后端。请在托盘「设置后端文件夹」中指定 dsh CLI 所在目录。".to_string()
            })?;
            set_status("starting", None);
            if let Err(error) = spawn_wait(&cmd) {
                set_status("error", Some(error.clone()));
                return Err(error);
            }
            let ready_url = state()
                .lock()
                .unwrap()
                .url
                .clone()
                .unwrap_or_else(|| target(config).to_owned());
            if launch_probe(&ready_url) != LaunchProbe::Verified {
                let error = "后端启动后无法确认 DSH 已就绪，已取消打开。".to_string();
                set_status("error", Some(error.clone()));
                return Err(error);
            }
            Ok(ready_url)
        }
    }
}
pub fn watch(
    config: Value,
    changed: impl Fn() + Send + 'static,
    reload: impl Fn() + Send + 'static,
) {
    if !is_local(&config) {
        return;
    }
    thread::spawn(move || {
        let mut last: Option<bool> = None;
        let mut failures = 0;
        loop {
            let up = alive(target(&config), 3000);
            if last.is_none()
                || (up && last == Some(false))
                || (!up && last == Some(true) && {
                    failures += 1;
                    failures >= 2
                })
            {
                let restarted = up && last == Some(false);
                last = Some(up);
                if is_local(&config) {
                    let mut s = state().lock().unwrap();
                    if s.status != "starting" {
                        s.status = if up { "running" } else { "stopped" };
                        s.error = None;
                    }
                }
                changed();
                if restarted {
                    reload();
                }
            }
            if up {
                failures = 0;
            }
            thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launch_requires_a_verified_dsh_page() {
        assert!(is_dsh_page(
            401,
            "text/html; charset=utf-8",
            r#"<form id="token-form"><dsh-device-pairing>"#
        ));
        assert!(is_dsh_page(
            401,
            "text/plain",
            "dsh web authentication required; reopen the URL printed by dsh web.\n"
        ));
        assert!(!is_dsh_page(401, "text/html", "<form>Sign in</form>"));
        assert!(is_dsh_page(
            200,
            "text/html; charset=utf-8",
            "<script>window.__DSH_BOOT__ = {}</script>"
        ));
        assert!(!is_dsh_page(
            200,
            "text/html",
            "<html>another application</html>"
        ));
        assert!(!is_dsh_page(401, "text/html", "window.__DSH_BOOT__"));
        assert!(!is_dsh_page(200, "application/json", "window.__DSH_BOOT__"));
    }
    #[test]
    fn launch_probe_never_sends_a_stored_token_and_uses_the_ready_port() {
        use std::io::Write;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/?token=private", listener.local_addr().unwrap());
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut lines = BufReader::new(&stream).lines();
            let line = lines.next().unwrap().unwrap();
            for header in lines {
                if header.unwrap().is_empty() {
                    break;
                }
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\nwindow.__DSH_BOOT__").unwrap();
            line
        });
        let result = launch_probe(&url);
        assert_eq!(worker.join().unwrap(), "GET / HTTP/1.1");
        assert_eq!(result, LaunchProbe::Verified);
        assert_eq!(launch_probe(&url), LaunchProbe::Down);
    }
    #[test]
    fn launch_remote_returns_target_without_local_operations() {
        assert_eq!(
            launch_url(&json!({"targetUrl":"https://example.com/path"})).unwrap(),
            "https://example.com/path"
        );
    }
    #[test]
    fn external_stop_accepts_only_explicit_verified_outcome() {
        assert!(external_stop_result(true, "DSH_STOPPED").is_ok());
        assert!(external_stop_result(true, "DSH_ABSENT").is_err());
        assert!(external_stop_result(true, "node.exe server.js").is_err());
        assert!(external_stop_result(false, "DSH_STOPPED").is_err());
        assert!(external_stop_result(true, "").is_err());
    }
    #[test]
    fn external_stop_script_requires_handle_command_and_matching_listener() {
        assert!(EXTERNAL_STOP_SCRIPT.contains("$p.Handle"));
        assert!(EXTERNAL_STOP_SCRIPT.contains("Win32_Process"));
        assert!(EXTERNAL_STOP_SCRIPT.contains("Get-NetTCPConnection"));
        assert!(EXTERNAL_STOP_SCRIPT.contains("$p.HasExited"));
        assert!(EXTERNAL_STOP_SCRIPT.contains("$p.Kill()"));
        assert!(!EXTERNAL_STOP_SCRIPT.contains("taskkill"));
    }
    #[test]
    fn progress_hides_token_and_ansi() {
        assert_eq!(
            safe_line("\x1b[32mdsh web: http://127.0.0.1:3080/?token=secret\x1b[0m"),
            "dsh web: [地址已隐藏]"
        );
        assert_eq!(safe_line("  loading plugins  "), "loading plugins");
        assert_eq!(safe_line("TOKEN=secret"), "[敏感信息已隐藏]");
    }
    #[test]
    fn command_path_rejects_cmd_expansion() {
        assert!(safe_cmd_path(Path::new("C:\\Program Files\\dsh.cmd")));
        assert!(!safe_cmd_path(Path::new("C:\\%TEMP%\\dsh.cmd")));
        assert!(!safe_cmd_path(Path::new("C:\\bad\"name.cmd")));
    }
    #[test]
    fn ready_marker_requires_complete_line_and_preserves_token() {
        assert_eq!(
            parse_ready_url("dsh web: http://127.0.0.1:3080/?token=abc", 3080),
            None
        );
        assert_eq!(
            parse_ready_url(
                "dsh web: http://127.0.0.1:3080/?token=abc\n"
                    .replace("\\n", "\n")
                    .as_str(),
                3080
            ),
            Some("http://127.0.0.1:3080/?token=abc".into())
        );
    }
    #[test]
    fn ignores_plugin_url_and_accepts_legacy_default_port() {
        assert_eq!(
            parse_ready_url("dsh web: http://127.0.0.1:3080@example.com:9090/\n", 3080),
            None
        );
        assert_eq!(parse_ready_url("plugin http://127.0.0.1:4567/", 3080), None);
        assert_eq!(
            parse_ready_url("http://127.0.0.1:3080/", 3080),
            Some("http://127.0.0.1:3080/".into())
        );
    }
    #[test]
    fn remote_targets_are_not_local() {
        assert!(!is_local(
            &serde_json::json!({"targetUrl":"https://example.com"})
        ));
        assert!(is_local(
            &serde_json::json!({"targetUrl":"http://127.0.0.1:3080/path"})
        ));
    }
}
