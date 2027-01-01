use serde_json::{json, Value};
use std::collections::BTreeSet;

#[cfg(any(test, target_arch = "wasm32"))]
mod policy;

const STORAGE: &str = "storage.local";
const READ: &str = "campus.enrollment.read";
const SUBMIT: &str = "campus.enrollment.submit";
const MAX_SECTIONS: usize = 50;
const NOTE_LIMIT: usize = 25;

#[derive(Default)]
struct Draft {
    sections: Vec<Section>,
    opening: String,
    start_ms: Option<i64>,
}

struct Section {
    id: String,
    note: String,
}

impl Draft {
    fn load(value: &Value) -> Self {
        let mut seen = BTreeSet::new();
        let sections = value["sections"].as_array().into_iter().flatten().filter_map(|item| {
            let id = item["id"].as_str()?;
            if !valid_id(id) || !seen.insert(id) {
                return None;
            }
            let note = item["note"].as_str().unwrap_or_default().chars().take(NOTE_LIMIT).collect();
            Some(Section { id: id.to_owned(), note })
        }).take(MAX_SECTIONS).collect();
        let opening = value["opening"].as_str().filter(|text| local_timestamp(text).is_some()).unwrap_or_default().to_owned();
        let start_ms = value["startMs"].as_i64().filter(|_| !opening.is_empty());
        Self { sections, opening, start_ms }
    }

    fn serialize(&self) -> Value {
        json!({"sections": self.sections.iter().map(|section| json!({"id": section.id,"note": section.note})).collect::<Vec<_>>(),
            "opening": self.opening, "startMs": self.start_ms})
    }
}

#[derive(Default)]
struct App {
    draft: Draft,
    input: String,
    state: Value,
    notice: Option<String>,
    school_status: Option<Value>,
    loading: bool,
    saving: bool,
    dirty: bool,
    draft_error: bool,
    save_error: bool,
    state_pending: bool,
    state_dirty: bool,
    state_loaded: bool,
    state_error: bool,
    operation: Option<&'static str>,
}

impl App {
    fn start() -> Self {
        Self {
            loading: true,
            ..Self::default()
        }
    }

    fn active(&self) -> bool {
        matches!(self.state["phase"].as_str(), Some("scheduled" | "waiting" | "preparing" | "running" | "dispatching" | "cancelling"))
    }

    fn locked(&self) -> bool {
        self.loading || self.draft_error || !self.state_loaded || self.active() || self.operation.is_some()
    }

    fn request_state(&mut self, messages: &mut Vec<Value>) {
        if !self.state_pending {
            self.state_pending = true;
            messages.push(request("state", READ, "getState", json!({})));
        }
    }

    fn save(&mut self, messages: &mut Vec<Value>) {
        if self.saving {
            self.dirty = true;
        } else {
            self.saving = true;
            self.dirty = false;
            self.save_error = false;
            messages.push(request("save", STORAGE, "saveDraft", json!({"value": self.draft.serialize()})));
        }
    }

    fn add_sections(&mut self) -> Result<(), &'static str> {
        let mut ids = self.input.split(|ch: char| ch.is_whitespace() || ",，、;；".contains(ch)).filter(|id| !id.is_empty()).peekable();
        if ids.peek().is_none() {
            return Err("请填写教学班编号。");
        }
        let mut seen: BTreeSet<&str> = self.draft.sections.iter().map(|section| section.id.as_str()).collect();
        let mut additions = Vec::new();
        for id in ids {
            if !valid_id(id) {
                return Err("请输入带班次后缀的编号，如 TB001WY24Ⅱ-576。");
            }
            if seen.insert(id) {
                additions.push(Section { id: id.to_owned(), note: String::new() });
            }
            if seen.len() > MAX_SECTIONS {
                return Err("最多添加 50 个教学班。");
            }
        }
        self.draft.sections.extend(additions);
        self.input.clear();
        Ok(())
    }

    fn edit_section(&mut self, action: &str, value: &Value) -> bool {
        let Some(id) = value["id"].as_str() else { return false };
        let Some(index) = self.draft.sections.iter().position(|section| section.id == id) else { return false };
        match action {
            "move" => {
                let Some(to) = value["to"].as_u64().filter(|to| *to < self.draft.sections.len() as u64) else { return false };
                let section = self.draft.sections.remove(index);
                self.draft.sections.insert(to as usize, section);
            }
            "note" => {
                let Some(note) = value["note"].as_str() else { return false };
                self.draft.sections[index].note = note.chars().take(NOTE_LIMIT).collect();
            }
            "remove" => { self.draft.sections.remove(index); }
            _ => return false,
        }
        true
    }

    fn set_opening(&mut self, value: &Value) {
        let opening = value.as_str().or_else(|| value["local"].as_str()).or_else(|| value["value"].as_str()).unwrap_or_default();
        let local_ms = local_timestamp(opening);
        self.draft.opening = if local_ms.is_some() { opening.to_owned() } else { String::new() };
        self.draft.start_ms = local_ms.and_then(|local| {
            value["epochMs"].as_i64().filter(|epoch| epoch.abs_diff(local) <= 50_400_000)
        });
    }

    fn handle_ui(&mut self, event: &Value, messages: &mut Vec<Value>) {
        let id = event["controlId"].as_str().unwrap_or_default();
        let action = event["action"].as_str().unwrap_or_default();
        let value = &event["value"];
        match (id, action) {
            ("read-state", "click") => self.request_state(messages),
            ("retry-draft", "click") if self.draft_error && !self.loading => {
                self.loading = true;
                messages.push(request("load", STORAGE, "loadDraft", json!({})));
            }
            ("retry-save", "click") if self.save_error && !self.saving => self.save(messages),
            ("verify-login", "click") if self.operation.is_none() && !self.active() => {
                self.notice = None;
                self.school_status = None;
                self.operation = Some("verify");
                messages.push(request("verify", READ, "verifyLogin", json!({})));
            }
            ("cancel-plan", "click") if self.operation.is_none() && self.active() => {
                self.notice = None;
                self.operation = Some("cancel");
                messages.push(request("cancel", SUBMIT, "cancelPlan", json!({})));
            }
            _ if self.locked() => {}
            ("section-input", "change") => {
                self.input = value.as_str().unwrap_or_default().chars().take(4_000).collect();
            }
            ("add-sections", "click") => {
                self.notice = None;
                match self.add_sections() {
                    Ok(()) => self.save(messages),
                    Err(error) => self.notice = Some(error.to_owned()),
                }
            }
            ("course-list", _) if matches!(action, "move" | "note" | "remove") => {
                if self.edit_section(action, value) {
                    self.save(messages);
                }
            }
            ("opening", "change") => {
                self.set_opening(value);
                self.save(messages);
            }
            ("confirm-plan", "click") if !self.saving && !self.save_error && !self.draft.sections.is_empty() => {
                self.notice = None;
                let Some(start_ms) = self.draft.start_ms else {
                    self.notice = Some("请选择有效的开始时间。".into());
                    return;
                };
                self.operation = Some("confirm");
                let sections: Vec<_> = self.draft.sections.iter().map(|section| &section.id).collect();
                messages.push(request("confirm", SUBMIT, "confirmPlan", json!({"sections": sections, "startMs": start_ms})));
            }
            _ => {}
        }
    }

    fn handle_result(&mut self, event: &Value, messages: &mut Vec<Value>) {
        let request_id = event["requestId"].as_str().unwrap_or_default();
        let ok = event["ok"] == true;
        let value = &event["value"];
        let has_phase = value["phase"].as_str().is_some_and(|phase| !phase.is_empty());
        let error = || event["error"]["message"].as_str().unwrap_or("操作未完成，请重试。").to_owned();
        match request_id {
            "load" if self.loading => {
                self.loading = false;
                self.draft_error = !ok;
                if ok {
                    self.draft = Draft::load(value);
                }
            }
            "save" if self.saving => {
                self.saving = false;
                if self.dirty {
                    self.save(messages);
                } else if !ok {
                    self.save_error = true;
                }
            }
            "state" if self.state_pending => {
                self.state_pending = false;
                if std::mem::take(&mut self.state_dirty) {
                    self.request_state(messages);
                } else {
                    self.state_error = !ok || !has_phase;
                    if !self.state_error {
                        self.state = value.clone();
                        self.state_loaded = true;
                    }
                }
            }
            op if self.operation == Some(op) => {
                self.operation = None;
                if ok && has_phase {
                    self.state = value.clone();
                    self.state_loaded = true;
                    self.state_error = false;
                    self.state_dirty = self.state_pending;
                } else if !ok {
                    self.notice = Some(error());
                } else if op == "verify" {
                    self.school_status = Some(value.clone());
                }
                self.request_state(messages);
            }
            _ => {}
        }
    }

    fn handle(&mut self, event: &Value) -> Vec<Value> {
        let mut messages = Vec::new();
        if event["protocol"] != 1 {
            return messages;
        }
        match event["type"].as_str() {
            Some("host.ui.event") => self.handle_ui(event, &mut messages),
            Some("host.capability.result") => self.handle_result(event, &mut messages),
            Some("host.capability.changed") if event["capability"] == READ => self.request_state(&mut messages),
            _ => return messages,
        }
        messages.push(self.render());
        messages
    }

    fn render(&self) -> Value {
        let locked = self.locked();
        let sections: Vec<_> = self.draft.sections.iter().map(|section| {
            json!({"id":section.id,"label":section.id,"note":section.note})
        }).collect();
        let count = sections.len();
        let mut priority = vec![
            json!({
                "type":"field","id":"section-input","label":"完整教学班编号",
                "description":"从学校选课页面复制“通知单编号”。",
                "value":self.input,"placeholder":"如 TB001WY24Ⅱ-576；每行一个或用逗号分隔",
                "multiline":true,"disabled":locked
            }),
            json!({"type":"button","id":"add-sections","label":"添加教学班","action":"click","appearance":"primary","disabled":locked}),
        ];
        if self.draft_error {
            priority.push(notice("warning", "草稿读取失败"));
            priority.push(button("retry-draft", "重试读取草稿", self.loading));
        }
        if self.save_error {
            priority.push(notice("warning", "草稿保存失败"));
            priority.push(button("retry-save", "重试保存草稿", self.saving));
        }
        if let Some(text) = &self.notice {
            priority.push(notice("info", text));
        }
        if count > 1 && self.active() {
            priority.push(json!({"type":"text","text":"取消计划后可排序。"}));
        }
        priority.push(json!({"type":"sortable-list","id":"course-list","items":sections,"noteLimit":NOTE_LIMIT,"disabled":locked}));
        let mut execution = vec![json!({
            "type":"field","id":"opening","label":"选课开放时间（本机时间）","value":self.draft.opening,
            "inputType":"datetime-local","disabled":locked
        })];
        if count > 0 || self.active() {
            execution.push(json!({"type":"text","text":"关闭微湖大、退出或换号会停止后续提交。"}));
        }
        execution.push(json!({
            "type":"button","id":"confirm-plan","label":"核对并确认计划","action":"click",
            "appearance":"primary","fullWidth":true,
            "disabled":locked || self.saving || self.save_error || count == 0 || self.draft.start_ms.is_none()
        }));
        let mut nodes = vec![
            json!({"type":"panels","panels":[
                {"title":"优先列表","count":count,"items":priority},
                {"title":"执行设置","items":execution}
            ]}),
        ];
        nodes.push(json!({"type":"heading","level":3,"text":"选课状态"}));
        let busy = self.operation.is_some();
        let mut actions = vec![button("read-state", "刷新状态", self.state_pending), button("verify-login", "验证教务登录", busy || self.active())];
        if self.active() {
            actions.push(button("cancel-plan", "取消计划", busy));
        }
        nodes.push(json!({"type":"actions","items":actions}));
        if let Some(school) = &self.school_status {
            if let Some(message) = school["message"].as_str() {
                nodes.push(notice("success", message));
            }
            let selected = match school["selectedCount"].as_u64() {
                Some(count) => format!("已选 {count} 个教学班。"),
                None => "未能读取已选记录。".to_owned(),
            };
            nodes.push(json!({"type":"text","text":selected}));
            if let Some(end_ms) = school["roundEndsAt"].as_i64() {
                if end_ms.abs_diff(0) <= 8_640_000_000_000_000 {
                    nodes.push(json!({"type":"datetime","label":"学校轮次结束","epochMs":end_ms}));
                }
            }
        }
        if self.state_error {
            nodes.push(notice("warning", "未能读取计划状态"));
        }
        if self.state_loaded {
            self.render_plan_status(&mut nodes);
        }
        json!({"protocol":1,"type":"plugin.view","view":{"protocol":1,"title":"选课助手","showTitle":false,"nodes":nodes}})
    }

    fn render_plan_status(&self, nodes: &mut Vec<Value>) {
        if self.state_error {
            nodes.push(json!({"type":"text","text":"上次状态"}));
        }
        let phase = self.state["phase"].as_str().unwrap_or_default();
        let rows = self.state["rows"].as_array().filter(|rows| !rows.is_empty());
        let credit_limited = phase == "credit-limit" || self.state["reason"] == "credit-limit"
            || rows.is_some_and(|rows| rows.iter().any(|row| row["status"] == "credit-limit"));
        let description = phase_label(phase);
        let message = self.state["message"].as_str().filter(|text| !text.is_empty()).unwrap_or(description);
        let message = match self.state["creditLimit"].as_f64().filter(|_| credit_limited) {
            Some(limit) => format!("{}（上限 {limit} 学分）。", message.trim_end_matches(['。', '.'])),
            _ => message.to_owned(),
        };
        nodes.push(notice("info", &message));
        if let (Some(start_ms), Some(end_ms)) = (self.state["startMs"].as_i64(), self.state["endMs"].as_i64()) {
            if start_ms >= 0 && end_ms <= 8_640_000_000_000_000 && end_ms >= start_ms {
                nodes.push(json!({"type":"datetime","label":"计划开始","epochMs":start_ms}));
                nodes.push(json!({"type":"datetime","label":"计划截止","epochMs":end_ms}));
            }
        }
        if let Some(rows) = rows {
            let mut has_unconfirmed = false;
            let rows: Vec<_> = rows.iter().take(MAX_SECTIONS).filter_map(|row| {
                let id = row["id"].as_str()?;
                let status = row["status"].as_str().unwrap_or_default();
                has_unconfirmed |= unconfirmed(status);
                Some(json!({"id":id,"cells":[id, status_label(status)]}))
            }).collect();
            nodes.push(json!({"type":"table","headers":["教学班编号","状态"],"rows":rows}));
            if has_unconfirmed {
                nodes.push(notice("warning", "请核对学校的已选记录。"));
            }
        }
    }
}


fn button(id: &str, label: &str, disabled: bool) -> Value {
    json!({"type":"button","id":id,"label":label,"action":"click","disabled":disabled})
}

fn notice(tone: &str, text: &str) -> Value {
    json!({"type":"notice","tone":tone,"text":text})
}

fn request(id: &str, capability: &str, operation: &str, payload: Value) -> Value {
    json!({"protocol":1,"type":"plugin.capability.request","requestId":id,"capability":capability,"operation":operation,"payload":payload})
}

fn phase_label(phase: &str) -> &str {
    match phase {
        "scheduled" | "waiting" => "等待计划开始",
        "preparing" => "正在准备教务会话",
        "running" | "dispatching" => "计划执行中",
        "done" | "completed" => "计划已结束",
        "cancelled" => "计划已取消",
        "cancelling" => "正在取消计划",
        "credit-limit" => "学校返回学分超限",
        "blocked" | "stopped" => "计划已停止",
        "idle" => "当前没有执行中的计划",
        _ => "状态待核对",
    }
}

fn status_label(status: &str) -> &str {
    match status {
        "pending" | "not-attempted" => "未尝试",
        "checking" | "current" | "processing" | "submitting" => "处理中",
        "selected" | "success" => "已选中",
        "full" | "no-capacity" => "人数已满",
        "duplicate" | "same-course" => "已有同课教学班",
        "conflict" => "时间冲突",
        "schedule-unknown" => "排课待核对",
        "credit-limit" => "学分超限",
        "rejected" => "学校拒绝选课",
        "skipped" => "已跳过",
        _ if unconfirmed(status) => "结果待核对",
        _ => "状态待核对",
    }
}

fn unconfirmed(status: &str) -> bool {
    matches!(status, "uncertain" | "unconfirmed" | "unknown")
}

fn valid_id(id: &str) -> bool {
    let Some((course, suffix)) = id.rsplit_once('-') else { return false };
    id.len() <= 128 && !suffix.is_empty() && suffix.bytes().all(|ch| ch.is_ascii_digit())
        && course.split(['-', '_']).all(|part| !part.is_empty() && part.chars().all(char::is_alphanumeric))
}

fn local_timestamp(value: &str) -> Option<i64> {
    if !matches!(value.len(), 16 | 19) || !value.is_ascii() || &value[4..5] != "-" || &value[7..8] != "-"
        || &value[10..11] != "T" || &value[13..14] != ":" || (value.len() == 19 && &value[16..17] != ":") {
        return None;
    }
    let part = |start, end| -> Option<i64> {
        let digits: &str = &value[start..end];
        digits.bytes().all(|ch| ch.is_ascii_digit()).then(|| digits.parse().ok()).flatten()
    };
    let year = part(0, 4)?;
    let month = part(5, 7)?;
    let day = part(8, 10)?;
    let hour = part(11, 13)?;
    let minute = part(14, 16)?;
    let second = if value.len() == 19 { part(17, 19)? } else { 0 };
    let leap = |year| year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    if year < 1 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let month_lengths = [31, if leap(year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=month_lengths[month as usize - 1]).contains(&day) {
        return None;
    }
    let prior_year = year - 1;
    let days = prior_year * 365 + prior_year / 4 - prior_year / 100 + prior_year / 400 - 719_162
        + month_lengths[..month as usize - 1].iter().sum::<i64>() + day - 1;
    Some((days * 86_400 + hour * 3_600 + minute * 60 + second) * 1_000)
}

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::*;
    use std::sync::Mutex;

    const MAX_INPUT: usize = 1_000_000;
    static APP: Mutex<Option<App>> = Mutex::new(None);
    static mut INPUT: [u8; MAX_INPUT] = [0; MAX_INPUT];

    #[link(wasm_import_module = "whuda_host")]
    extern "C" {
        fn emit(ptr: u32, len: u32);
        fn read_input(ptr: u32, capacity: u32) -> u32;
        fn write_output(ptr: u32, len: u32) -> u32;
    }

    #[no_mangle]
    pub extern "C" fn alloc(len: u32) -> u32 {
        if len == 0 || len as usize > MAX_INPUT {
            return 0;
        }
        std::ptr::addr_of_mut!(INPUT) as u32
    }

    fn publish(value: Value) {
        let bytes = value.to_string();
        let ptr = bytes.as_ptr() as u32;
        let len = bytes.len() as u32;
        unsafe {
            if write_output(ptr, len) == len {
                emit(ptr, len);
            }
        }
    }

    fn read_message(ptr: u32, len: u32) -> Option<Value> {
        if len == 0 || len as usize > MAX_INPUT || ptr != std::ptr::addr_of_mut!(INPUT) as u32 {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
        serde_json::from_slice(bytes).ok()
    }

    #[no_mangle]
    pub extern "C" fn plugin_start() {
        unsafe { read_input(0, 0) };
        let mut app = App::start();
        let mut messages = vec![json!({"protocol":1,"type":"plugin.ready"}), app.render(), request("load", STORAGE, "loadDraft", json!({}))];
        app.request_state(&mut messages);
        if let Ok(mut state) = APP.lock() {
            *state = Some(app);
        }
        for message in messages {
            publish(message);
        }
    }

    #[no_mangle]
    pub extern "C" fn on_host_message(ptr: u32, len: u32) {
        let Some(event) = read_message(ptr, len) else { return };
        let messages = APP.lock().ok().and_then(|mut state| state.as_mut().map(|app| app.handle(&event))).unwrap_or_default();
        for message in messages {
            publish(message);
        }
    }

    #[no_mangle]
    pub extern "C" fn enrollment_policy_v1(ptr: i32, len: i32) -> i32 {
        if !(1..=262_144).contains(&len) {
            return policy::Decision::Incomplete as i32;
        }
        read_message(ptr as u32, len as u32)
            .map_or(policy::Decision::Incomplete, |input| policy::evaluate(&input)) as i32
    }
}
