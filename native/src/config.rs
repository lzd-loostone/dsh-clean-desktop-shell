use serde_json::{json, Value};
use std::path::PathBuf;

fn defaults() -> Value {
    json!({"targetUrl":"http://127.0.0.1:3080","backendPath":null,"overlay":{
        "browser":"system","appWindow":true,
        "enabled":true,"opacity":0.86,"theme":"dark","fontSize":13,"side":"right",
        "anchorY":null,"orbSize":56,"bubbleTimeout":5000,"edgeSnap":true,"pos":null
    }})
}

pub fn home() -> PathBuf {
    std::env::var_os("DSH_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".dsh")
        })
}

fn config_path() -> PathBuf {
    let appdata = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
                .join("AppData")
                .join("Roaming")
        });
    appdata.join("DSH Clean Desktop Shell").join("config.json")
}

fn rounded(v: &Value) -> Option<Value> {
    let n = v.as_f64().filter(|n| n.is_finite())?;
    let n = (n + 0.5).floor();
    if n >= i64::MIN as f64 && n < i64::MAX as f64 {
        Some(json!(n as i64))
    } else {
        serde_json::Number::from_f64(n).map(Value::Number)
    }
}

pub fn patch(config: &mut Value, overlay: &Value) {
    if !config.is_object() {
        *config = defaults();
    }
    if !config["overlay"].is_object() {
        config["overlay"] = defaults()["overlay"].clone();
    }
    let Some(src) = overlay.as_object() else {
        return;
    };
    let dst = config["overlay"].as_object_mut().unwrap();
    for (key, value) in src {
        let validated = match key.as_str() {
            "enabled" | "edgeSnap" | "appWindow" if value.is_boolean() => Some(value.clone()),
            "browser"
                if value
                    .as_str()
                    .is_some_and(|id| id == "system" || crate::browser::known(id)) =>
            {
                Some(value.clone())
            }
            "opacity" if value.as_f64().map_or(false, |v| (0.2..=1.0).contains(&v)) => {
                Some(value.clone())
            }
            "theme" if matches!(value.as_str(), Some("dark" | "light")) => Some(value.clone()),
            "side" if matches!(value.as_str(), Some("left" | "right")) => Some(value.clone()),
            "fontSize" | "orbSize" | "bubbleTimeout" => {
                let (lo, hi) = match key.as_str() {
                    "fontSize" => (11.0, 18.0),
                    "orbSize" => (40.0, 96.0),
                    _ => (2000.0, 20000.0),
                };
                if value.as_f64().map_or(false, |n| n >= lo && n <= hi) {
                    rounded(value)
                } else {
                    None
                }
            }
            "anchorY" if value.is_null() => Some(Value::Null),
            "anchorY" => rounded(value),
            "pos" if value.is_null() => Some(Value::Null),
            "pos" if value.is_object() => match (rounded(&value["x"]), rounded(&value["y"])) {
                (Some(x), Some(y)) => Some(json!({"x":x,"y":y})),
                _ => None,
            },
            _ => None,
        };
        if let Some(v) = validated {
            dst.insert(key.clone(), v);
        }
    }
}

fn normalize(raw: &Value) -> Value {
    let mut config = defaults();
    config["shortcutPrompted"] = json!(raw["shortcutPrompted"] == true);
    if let Some(url) = raw["targetUrl"]
        .as_str()
        .filter(|v| reqwest::Url::parse(v).is_ok_and(|u| matches!(u.scheme(), "http" | "https")))
    {
        config["targetUrl"] = json!(url);
    }
    if raw
        .get("backendPath")
        .map_or(false, |v| v.is_string() || v.is_null())
    {
        config["backendPath"] = raw["backendPath"].clone();
    }
    patch(&mut config, &raw["overlay"]);
    config
}

pub fn load() -> Value {
    let raw = std::fs::read(config_path())
        .ok()
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .unwrap_or(Value::Null);
    normalize(&raw)
}

pub fn save(config: &Value) -> Result<(), String> {
    let path = config_path();
    let dir = path.parent().ok_or_else(|| "配置目录无效".to_owned())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_file_name("config.json.tmp");
    let bytes = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_preference_defaults_and_round_trip() {
        let mut c = normalize(&json!({}));
        assert_eq!(c["overlay"]["browser"], "system");
        assert_eq!(c["overlay"]["appWindow"], true);
        patch(&mut c, &json!({"browser":"ego","appWindow":false}));
        patch(
            &mut c,
            &json!({"browser":"untrusted.exe","appWindow":"false"}),
        );
        let saved = normalize(&c);
        assert_eq!(saved["overlay"]["browser"], "ego");
        assert_eq!(saved["overlay"]["appWindow"], false);
    }
    #[test]
    fn shortcut_prompt_survives_reload_but_is_not_inferred_from_legacy_settings() {
        assert_eq!(normalize(&json!({}))["shortcutPrompted"], false);
        assert_eq!(
            normalize(&json!({"shortcutPrompted":true}))["shortcutPrompted"],
            true
        );
        assert_eq!(
            normalize(&json!({"shortcutPrompted":"false"}))["shortcutPrompted"],
            false
        );
    }
    use serde_json::json;

    #[test]
    fn defaults_and_load_validation_match_electron() {
        let c = normalize(
            &json!({"targetUrl":"", "backendPath":42, "overlay":{"opacity":0.1,"fontSize":13.6,"side":"left","orbSize":97,"pos":{"x":-1.5,"y":2.6},"unknown":1}}),
        );
        assert_eq!(c["targetUrl"], "http://127.0.0.1:3080");
        assert_eq!(
            normalize(&json!({"targetUrl":"file:///C:/test.cmd"}))["targetUrl"],
            "http://127.0.0.1:3080"
        );
        assert!(c["backendPath"].is_null());
        assert_eq!(c["overlay"]["opacity"], 0.86);
        assert_eq!(c["overlay"]["fontSize"], 14);
        assert_eq!(c["overlay"]["side"], "left");
        assert_eq!(c["overlay"]["orbSize"], 56);
        assert_eq!(c["overlay"]["pos"], json!({"x":-1,"y":3}));
        assert!(c["overlay"].get("unknown").is_none());
    }
    #[test]
    fn patch_keeps_other_fields_and_ignores_invalid_values() {
        let mut c =
            normalize(&json!({"targetUrl":"https://example.com", "overlay":{"theme":"light"}}));
        patch(
            &mut c,
            &json!({"opacity":0.5,"theme":"bad","edgeSnap":false,"anchorY":null}),
        );
        assert_eq!(c["targetUrl"], "https://example.com");
        assert_eq!(c["overlay"]["theme"], "light");
        assert_eq!(c["overlay"]["opacity"], 0.5);
        assert_eq!(c["overlay"]["edgeSnap"], false);
        assert!(c["overlay"]["anchorY"].is_null());
    }
}
