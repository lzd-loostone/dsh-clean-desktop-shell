use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
struct Answer {
    selected: Vec<String>,
    custom: String,
}

#[derive(Default)]
pub struct Form {
    state: Value,
    signature: Option<(Value, Value, bool)>,
    pub page: usize,
    answers: HashMap<String, Answer>,
    pub settled: Option<String>,
}

impl Form {
    pub fn sync(&mut self, state: &Value) {
        let sig = (
            state["sessionId"].clone(),
            state["sinceTs"].clone(),
            state["kind"] == "question",
        );
        if self.signature.as_ref() != Some(&sig) {
            self.signature = Some(sig);
            self.page = 0;
            self.answers.clear();
            self.settled = None;
        }
        self.state = state.clone();
        self.page = self.page.min(self.pages().len().saturating_sub(1));
    }

    fn pages(&self) -> &[Value] {
        self.state["pages"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    fn key(page: &Value) -> String {
        page["id"].to_string()
    }
    pub fn current_page(&self) -> Option<&Value> {
        self.pages().get(self.page)
    }
    pub fn text(&self) -> &str {
        self.current_page()
            .and_then(|p| self.answers.get(&Self::key(p)))
            .map(|a| a.custom.as_str())
            .unwrap_or("")
    }
    pub fn selected(&self, label: &str) -> bool {
        self.current_page()
            .and_then(|p| self.answers.get(&Self::key(p)))
            .is_some_and(|a| a.selected.iter().any(|s| s == label))
    }
    fn answered(&self, page: &Value) -> bool {
        self.answers.get(&Self::key(page)).is_some_and(|a| {
            if page["opts"].as_array().is_some_and(|a| !a.is_empty()) {
                !a.selected.is_empty()
            } else {
                !a.custom.trim().is_empty()
            }
        })
    }
    pub fn answered_count(&self) -> usize {
        self.pages().iter().filter(|p| self.answered(p)).count()
    }
    pub fn all_answered(&self) -> bool {
        !self.pages().is_empty() && self.answered_count() == self.pages().len()
    }
    pub fn input(&mut self, text: String) {
        if let Some(key) = self.current_page().map(Self::key) {
            self.answers.entry(key).or_default().custom = text;
        }
    }
    fn next_unanswered(&mut self) {
        let len = self.pages().len();
        for k in 1..=len {
            let i = (self.page + k) % len;
            if !self.answered(&self.pages()[i]) {
                self.page = i;
                break;
            }
        }
    }
    fn submit(&mut self) -> Option<Value> {
        if self.state["uiOnly"] == true || !self.all_answered() {
            return None;
        }
        let answers: Vec<Value> = self.pages().iter().map(|p| {
            let a = self.answers.get(&Self::key(p));
            let mut item = json!({"id": p["id"], "selected": a.map(|v| v.selected.clone()).unwrap_or_default()});
            if p.get("opts").is_none() || p["opts"].is_null() {
                if let Some(text) = a.map(|v| v.custom.trim()).filter(|v| !v.is_empty()) { item["custom"] = json!(text); }
            }
            item
        }).collect();
        let result = json!({"id":self.state["sessionId"], "action":"answer", "answers":answers});
        self.settled = Some("✓ 已提交，任务继续执行中…".into());
        Some(result)
    }
    pub fn handle(&mut self, action: &str, value: &Value) -> Option<Value> {
        if self.settled.is_some() {
            return None;
        }
        let id = self.state["sessionId"]
            .as_str()
            .filter(|id| !id.is_empty())?;
        if action == "detail" || action == "want-input" {
            return Some(json!({"id":id,"action":action}));
        }
        if action == "allow" || action == "reject" {
            let payload = json!({"id":id,"action":action});
            self.settled = Some(
                if action == "allow" {
                    "✓ 已允许一次，正在放行该任务…"
                } else {
                    "✗ 已拒绝该审批"
                }
                .into(),
            );
            return Some(payload);
        }
        if self.state["kind"] != "question" {
            return None;
        }
        match action {
            "prev" => self.page = self.page.saturating_sub(1),
            "next" => self.page = (self.page + 1).min(self.pages().len().saturating_sub(1)),
            "option" => {
                if self.state["uiOnly"] == true {
                    return None;
                }
                let label = value.as_str()?;
                let p = self.current_page()?;
                if !p["opts"]
                    .as_array()
                    .is_some_and(|opts| opts.iter().any(|o| o.as_str() == Some(label)))
                {
                    return None;
                }
                let key = Self::key(p);
                let multi = p["multi"] == true;
                let a = self.answers.entry(key).or_default();
                if multi {
                    if let Some(i) = a.selected.iter().position(|x| x == label) {
                        a.selected.remove(i);
                    } else {
                        a.selected.push(label.into());
                    }
                } else {
                    a.selected = vec![label.into()];
                    if self.pages().len() == 1 {
                        return self.submit();
                    }
                    self.next_unanswered();
                }
            }
            "submit" => {
                if self.all_answered() {
                    return self.submit();
                }
                if self.pages().len() > 1 {
                    self.next_unanswered();
                }
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn quick_pick_submits_exact_old_payload() {
        let mut f = Form::default();
        f.sync(&json!({"sessionId":"s","sinceTs":1,"kind":"question","pages":[{"id":"q","opts":["A","B"]}]}));
        assert_eq!(
            f.handle("option", &json!("B")),
            Some(json!({"id":"s","action":"answer","answers":[{"id":"q","selected":["B"]}]}))
        );
    }

    #[test]
    fn refresh_preserves_multi_answers_and_new_request_clears() {
        let mut f = Form::default();
        let s = json!({"sessionId":"s","sinceTs":1,"kind":"question","pages":[{"id":"q","opts":["A","B"],"multi":true}]});
        f.sync(&s);
        f.handle("option", &json!("A"));
        f.sync(&s);
        assert_eq!(
            f.handle("submit", &Value::Null),
            Some(json!({"id":"s","action":"answer","answers":[{"id":"q","selected":["A"]}]}))
        );
        let mut next = s;
        next["sinceTs"] = json!(2);
        f.sync(&next);
        assert!(f.handle("submit", &Value::Null).is_none());
    }

    #[test]
    fn free_text_and_multiple_pages_require_all_answers() {
        let mut f = Form::default();
        f.sync(&json!({"sessionId":"s","sinceTs":1,"kind":"question","pages":[{"id":"a"},{"id":"b","opts":["Y"]}]}));
        f.input("  hello  ".into());
        assert!(f.handle("submit", &Value::Null).is_none());
        assert_eq!(f.page, 1);
        f.handle("option", &json!("Y"));
        assert_eq!(
            f.handle("submit", &Value::Null),
            Some(
                json!({"id":"s","action":"answer","answers":[{"id":"a","selected":[],"custom":"hello"},{"id":"b","selected":["Y"]}]})
            )
        );
    }

    #[test]
    fn approval_actions_return_expected_payload() {
        let mut f = Form::default();
        f.sync(&json!({"sessionId":"s","kind":"approval"}));
        assert_eq!(
            f.handle("allow", &Value::Null),
            Some(json!({"id":"s","action":"allow"}))
        );
    }

    #[test]
    fn ui_only_questions_can_page_but_not_answer() {
        let mut f = Form::default();
        f.sync(&json!({"sessionId":"s","kind":"question","uiOnly":true,"pages":[{"id":"a"},{"id":"b","opts":["Y"]}]}));
        f.handle("next", &Value::Null);
        assert_eq!(f.page, 1);
        assert!(f.handle("option", &json!("Y")).is_none());
        assert!(!f.all_answered());
    }
}
