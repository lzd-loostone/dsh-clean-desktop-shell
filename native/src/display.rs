use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn number(v: &Value) -> f64 {
    v.as_f64().filter(|n| n.is_finite()).unwrap_or(0.0)
}
fn count(v: &Value) -> i64 {
    number(v).max(0.0).trunc() as i64
}
fn text<'a>(v: &'a Value, fallback: &'a str) -> &'a str {
    v.as_str().filter(|s| !s.is_empty()).unwrap_or(fallback)
}
fn label(n: i64) -> String {
    if n >= 10 {
        "9+".into()
    } else {
        n.to_string()
    }
}

pub fn age(since: &Value, now: &Value) -> String {
    let (Some(since), Some(now)) = (since.as_f64(), now.as_f64()) else {
        return String::new();
    };
    if !since.is_finite() || !now.is_finite() || since <= 0.0 || now < since {
        return String::new();
    }
    let sec = ((now - since) / 1000.0).floor() as u64;
    if sec < 60 {
        return format!("{sec} 秒前");
    }
    if sec < 3600 {
        let (minutes, seconds) = (sec / 60, sec % 60);
        return if seconds == 0 {
            format!("{minutes} 分钟前")
        } else {
            format!("{minutes} 分 {seconds} 秒前")
        };
    }
    let (hours, minutes) = (sec / 3600, (sec % 3600) / 60);
    if minutes == 0 {
        format!("{hours} 小时前")
    } else {
        format!("{hours} 小时 {minutes} 分前")
    }
}

fn ring(s: &Value) -> Value {
    let n = count(&s["childrenRunning"]);
    let pending =
        count(&s["approvals"]) + count(&s["questions"]) + count(&s["childrenPending"]) > 0;
    json!({"visible": n > 0, "count": n, "label": label(n), "tone": if pending {"attention"} else if n > 0 {"busy"} else {"idle"}, "animated": true})
}

pub struct Display {
    home: PathBuf,
    previous: HashSet<String>,
    unread: HashMap<String, (String, Value)>,
    marks: HashMap<String, f64>,
    kinds: HashMap<String, String>,
    first: bool,
}

impl Display {
    pub fn new(home: &Path) -> Self {
        let marks = std::fs::read(home.join("desktop-shell-read.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| v["read"].as_object().cloned())
            .map(|m| {
                m.into_iter()
                    .filter_map(|(k, v)| v.as_f64().filter(|n| n.is_finite()).map(|n| (k, n)))
                    .collect()
            })
            .unwrap_or_default();
        Self {
            home: home.to_path_buf(),
            previous: HashSet::new(),
            unread: HashMap::new(),
            marks,
            kinds: HashMap::new(),
            first: true,
        }
    }
    fn save(&self) {
        let path = self.home.join("desktop-shell-read.json");
        let tmp = self.home.join("desktop-shell-read.json.tmp");
        if std::fs::write(
            &tmp,
            json!({"read":self.marks,"updatedAt":now()}).to_string(),
        )
        .is_ok()
        {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
    pub fn read(&mut self, id: Option<&str>) {
        let ids: Vec<String> = match id {
            Some(s) if !s.is_empty() => vec![s.to_owned()],
            Some(_) => vec![],
            None => self.unread.keys().cloned().collect(),
        };
        if ids.is_empty() {
            return;
        }
        let time = now() as f64;
        for id in ids {
            self.marks.insert(id.clone(), time);
            self.unread.remove(&id);
        }
        self.save();
    }
    pub fn refresh(&mut self) -> (Value, bool) {
        let time = now();
        let path = self.home.join("desktop-shell-state.json");
        let exists = path.exists();
        let snap = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let empty = Vec::new();
        let list = snap
            .as_ref()
            .and_then(|v| v["sessions"].as_array())
            .unwrap_or(&empty);
        let mut rows = Vec::new();
        let mut seen = HashSet::new();
        let mut live_ids = HashSet::new();
        let mut running_count = 0;
        let mut children = snap
            .as_ref()
            .map(|s| count(&s["orphanChildren"]["running"]))
            .unwrap_or(0);
        for s in list {
            let id = text(&s["id"], "");
            if id.is_empty() {
                continue;
            }
            let name = text(&s["name"], id);
            let running = s["running"] == true;
            let approvals = count(&s["approvals"]);
            let questions = count(&s["questions"]);
            let child_count = count(&s["childrenRunning"]);
            seen.insert(id.to_owned());
            if self.previous.contains(id) && !running {
                let finished = s["finishedAt"].as_f64().unwrap_or(time as f64);
                if self.marks.get(id).map_or(true, |mark| finished > *mark) {
                    let at = if number(&s["finishedAt"]) != 0.0 {
                        s["finishedAt"].clone()
                    } else {
                        json!(time)
                    };
                    self.unread.insert(id.to_owned(), (name.to_owned(), at));
                }
            }
            if let Some(entry) = self.unread.get_mut(id) {
                entry.0 = name.to_owned();
            }
            if running {
                self.previous.insert(id.to_owned());
                running_count += 1;
            } else {
                self.previous.remove(id);
            }
            children += child_count;
            if running || approvals > 0 || questions > 0 || child_count > 0 {
                live_ids.insert(id.to_owned());
            }
            let kind = if approvals > 0 {
                "approval"
            } else if questions > 0 {
                "question"
            } else if running || child_count > 0 {
                "running"
            } else {
                continue;
            };
            let at = if kind == "running" && number(&s["startedAt"]) != 0.0 {
                s["startedAt"].clone()
            } else {
                s.get("lastChangeAt")
                    .filter(|v| v.is_number())
                    .cloned()
                    .unwrap_or(Value::Null)
            };
            let mut row =
                json!({"id":id,"name":name,"kind":kind,"at":at,"ring":ring(s),"live":true});
            if kind == "approval" {
                if let Some(a) = detail(s, "pendingApprovals", false) {
                    row["ap"] = a;
                }
            }
            if kind == "question" {
                if let Some(q) = detail(s, "pendingQuestions", true) {
                    row["q"] = q;
                }
            }
            rows.push(row);
        }
        if !seen.is_empty() {
            let before = self.marks.len();
            self.marks.retain(|id, _| seen.contains(id));
            if self.marks.len() > 500 {
                let mut sorted: Vec<_> =
                    self.marks.iter().map(|(id, t)| (id.clone(), *t)).collect();
                sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
                for (id, _) in sorted.into_iter().take(self.marks.len() - 500) {
                    self.marks.remove(&id);
                }
            }
            if self.marks.len() != before {
                self.save();
            }
        }
        for (id, (name, at)) in &self.unread {
            if !live_ids.contains(id) {
                rows.push(json!({"id":id,"name":name,"kind":"done","at":at,"ring":ring(&Value::Null),"live":false}));
            }
        }
        fn priority(row: &Value) -> i32 {
            match row["kind"].as_str().unwrap_or("") {
                "approval" => 0,
                "question" => 1,
                "running" => 2,
                _ => 3,
            }
        }
        rows.sort_by(|a, b| {
            priority(a)
                .cmp(&priority(b))
                .then_with(|| number(&b["at"]).total_cmp(&number(&a["at"])))
        });
        let mode = if !exists {
            "missing"
        } else if snap.is_none()
            || snap.as_ref().unwrap()["disposed"] == true
            || time as f64 - number(&snap.as_ref().unwrap()["ts"]) > 12000.0
        {
            "offline"
        } else if running_count > 0 {
            "active"
        } else {
            "idle"
        };
        let dead = mode == "missing" || mode == "offline";
        let approval = rows.iter().any(|r| r["kind"] == "approval");
        let question = rows.iter().any(|r| r["kind"] == "question");
        let done = rows.iter().any(|r| r["kind"] == "done");
        let orphan = snap
            .as_ref()
            .map(|s| count(&s["orphanChildren"]["running"]))
            .unwrap_or(0);
        let badge_count = if dead {
            0
        } else {
            rows.iter().filter(|r| r["live"] == true).count() as i64
                + if orphan > 0 { 1 } else { 0 }
        };
        let badge = json!({"visible":badge_count>0,"count":badge_count,"label":label(badge_count),"tone":if !dead && (approval || question) {"attention"} else if badge_count>0 {"busy"} else {"idle"},"animated":true});
        let mut changed = false;
        for row in &rows {
            let id = row["id"].as_str().unwrap_or("");
            let kind = row["kind"].as_str().unwrap_or("");
            if kind != "running" && self.kinds.get(id).map(String::as_str) != Some(kind) {
                changed = true;
            }
            self.kinds.insert(id.to_owned(), kind.to_owned());
        }
        let popup = !self.first && changed;
        self.first = false;
        (
            json!({"mode":mode,"runningCount":running_count,"rows":rows,"attention":{"approval":approval,"question":question,"unread":done},"now":time,"badge":badge,"breathing":!dead && running_count == 0 && children > 0}),
            popup,
        )
    }
}

fn detail(s: &Value, field: &str, question: bool) -> Option<Value> {
    let list = s[field].as_array()?;
    let first = list.first()?;
    let since = first
        .get("since")
        .filter(|v| v.is_number())
        .cloned()
        .unwrap_or_else(|| {
            s.get("lastChangeAt")
                .filter(|v| v.is_number())
                .cloned()
                .unwrap_or(json!(0))
        });
    let more = list.len() - 1;
    if question {
        Some(
            json!({"n":first.get("n").filter(|v| v.is_number()).cloned().unwrap_or(json!(0)),"uiOnly":first.get("uiOnly").and_then(Value::as_bool).unwrap_or(true),"pages":first.get("pages").filter(|v| v.is_array()).cloned().unwrap_or(json!([])),"since":since,"more":more}),
        )
    } else {
        let mut a =
            json!({"toolName":text(&first["toolName"],"未知工具"),"since":since,"more":more});
        if let Some(reason) = first["reason"].as_str().filter(|s| !s.is_empty()) {
            a["reason"] = json!(reason);
        }
        Some(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn home() -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!(
            "dsh-display-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }
    fn state(p: &std::path::Path, sessions: Value) {
        fs::write(
            p.join("desktop-shell-state.json"),
            json!({"ts": now(), "sessions": sessions}).to_string(),
        )
        .unwrap();
    }
    #[test]
    fn transitions_and_read_marks() {
        let p = home();
        state(&p, json!([{"id":"a","running":true}]));
        let mut d = Display::new(&p);
        assert_eq!(d.refresh().0["mode"], "active");
        state(&p, json!([{"id":"a","running":false,"finishedAt":1}]));
        let (v, popup) = d.refresh();
        assert!(popup);
        assert_eq!(v["rows"][0]["kind"], "done");
        d.read(None);
        assert_eq!(d.refresh().0["rows"].as_array().unwrap().len(), 0);
        assert!(p.join("desktop-shell-read.json").exists());
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn details_orphans_and_first_attention() {
        let p = home();
        state(
            &p,
            json!([{"id":"a","approvals":1,"pendingApprovals":[{"toolName":"shell"}],"childrenRunning":2}]),
        );
        let mut d = Display::new(&p);
        let (v, popup) = d.refresh();
        assert!(!popup);
        assert_eq!(v["rows"][0]["ap"]["toolName"], "shell");
        assert_eq!(v["rows"][0]["ring"]["count"], 2);
        assert_eq!(v["badge"]["tone"], "attention");
        fs::remove_dir_all(p).unwrap();
    }
    #[test]
    fn age_matches_approval_labels_at_boundaries() {
        assert_eq!(age(&json!(1000), &json!(9000)), "8 秒前");
        assert_eq!(age(&json!(1000), &json!(96000)), "1 分 35 秒前");
        assert_eq!(age(&json!(1000), &json!(61000)), "1 分钟前");
        assert_eq!(age(&json!(1000), &json!(7201000)), "2 小时前");
        assert_eq!(age(&json!(1000), &json!(7261000)), "2 小时 1 分前");
        assert_eq!(age(&json!(0), &json!(1000)), "");
        assert_eq!(age(&json!(2000), &json!(1000)), "");
        assert_eq!(age(&json!("1000"), &json!(2000)), "");
    }
    #[test]
    fn question_details_and_stale_badge() {
        let p = home();
        fs::write(p.join("desktop-shell-state.json"), json!({"ts":1,"orphanChildren":{"running":3},"sessions":[{"id":"q","questions":1,"pendingQuestions":[{"n":2,"uiOnly":false,"pages":[{"title":"A"}]},{}]}]}).to_string()).unwrap();
        let mut d = Display::new(&p);
        let (v, _) = d.refresh();
        assert_eq!(v["mode"], "offline");
        assert_eq!(v["badge"]["count"], 0);
        assert_eq!(v["rows"][0]["q"]["more"], 1);
        assert_eq!(v["rows"][0]["q"]["pages"][0]["title"], "A");
        fs::remove_dir_all(p).unwrap();
    }
}
