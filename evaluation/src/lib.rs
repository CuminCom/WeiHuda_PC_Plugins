use serde_json::{json, Value};
use std::alloc::{alloc as heap_alloc, Layout};
use std::{str, sync::Mutex};

const MAX_MESSAGE: usize = 1_000_000;

#[cfg(not(test))]
#[link(wasm_import_module = "whuda_host")]
extern "C" {
    fn emit(ptr: u32, len: u32);
    fn read_input(ptr: u32, capacity: u32) -> u32;
    fn write_output(ptr: u32, len: u32) -> u32;
}

#[no_mangle]
pub extern "C" fn alloc(len: u32) -> u32 {
    if len == 0 || len as usize > MAX_MESSAGE { return 0; }
    let layout = match Layout::from_size_align(len as usize, 8) { Ok(v) => v, Err(_) => return 0 };
    unsafe { heap_alloc(layout) as u32 }
}

#[cfg(test)]
#[no_mangle]
pub extern "C" fn emit(_ptr: u32, _len: u32) {}
#[cfg(test)]
#[no_mangle]
pub extern "C" fn read_input(_ptr: u32, _capacity: u32) -> u32 { 0 }
#[cfg(test)]
#[no_mangle]
pub extern "C" fn write_output(_ptr: u32, _len: u32) -> u32 { 0 }

#[derive(Default)]
struct App {
    tasks: Vec<Value>, selected_task: Option<String>, courses: Vec<Value>,
    xnxq: String, pjfs: String,
    selected: Vec<String>, expanded: Option<String>, drafts: serde_json::Map<String, Value>,
    load_index: usize, show_ratings: bool, stage_action: bool, finished_tasks: Vec<String>, notice: String, tone: &'static str,
    batch_id: String, batch_nonce: String, next_batch: u64,
    staged: Vec<String>, submit_pending: bool,  stage_only: bool, result_unknown: bool,
    waiting_request: Option<String>, next_request: u64, in_flight_course: Option<String>, in_flight_final: bool,
}

static APP: Mutex<Option<App>> = Mutex::new(None);

#[no_mangle]
pub extern "C" fn plugin_start() {
    let mut app = App { tone: "info", notice: "正在查询本学期评价课程…".into(), ..App::default() };
    let input_ptr = alloc(65_536);
    if input_ptr != 0 { let input_len = unsafe { read_input(input_ptr, 65_536) }; if input_len > 0 && input_len <= 65_536 { let bytes = unsafe { std::slice::from_raw_parts(input_ptr as *const u8, input_len as usize) }; if let Ok(input) = serde_json::from_slice::<Value>(bytes) { if input.get("tasks").is_some() { app.tasks = input.get("tasks").and_then(Value::as_array).cloned().unwrap_or_default(); } if let Some(stage_only)=input.get("stageOnly").and_then(Value::as_bool).or_else(|| input.pointer("/runtimeInput/stageOnly").and_then(Value::as_bool)) { app.stage_only=stage_only; } if let Some(term)=input.get("currentTerm").and_then(Value::as_str) { app.xnxq=term.chars().take(32).collect(); } if let Some(mode)=input.get("pjfs").and_then(Value::as_str) { app.pjfs=mode.chars().take(16).collect(); } if let Some(nonce)=input.get("batchNonce").and_then(Value::as_str) { app.batch_nonce=nonce.chars().filter(|c| c.is_ascii_alphanumeric() || *c=='-').take(64).collect(); } } } }
    if let Ok(mut state) = APP.lock() { *state = Some(app); }
    emit_json(json!({"protocol":1,"type":"plugin.ready"}));
    if let Ok(mut state) = APP.lock() { if let Some(app)=state.as_mut() { if !app.xnxq.trim().is_empty() && !app.pjfs.trim().is_empty() { app.read("listTasks",json!({"xnxq":app.xnxq.trim(),"pjfs":app.pjfs.trim()})); } } }

    render();
}

#[no_mangle]
pub extern "C" fn on_host_message(ptr: u32, len: u32) {
    if len == 0 || len as usize > MAX_MESSAGE { return; }
    let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) };
    let Ok(message) = serde_json::from_slice::<Value>(bytes) else { return; };
    {
        let Ok(mut state) = APP.lock() else { return; };
        let Some(app) = state.as_mut() else { return; };
        match message.get("type").and_then(Value::as_str) {
            Some("host.ui.event") => handle_ui(app, &message),
            Some("host.capability.result") => handle_result(app, &message),
            _ => return,
        }
    }
    render();
}

impl App {
    fn request(&mut self, capability: &str, operation: &str, payload: Value) {
        self.next_request += 1;
        let id = format!("eval-{}", self.next_request);
        self.waiting_request = Some(id.clone());
        emit_json(json!({"protocol":1,"type":"plugin.capability.request","requestId":id,"capability":capability,"operation":operation,"payload":payload}));
    }
    fn read(&mut self, operation: &str, payload: Value) { self.request("campus.evaluation.read", operation, payload); }
    fn write(&mut self, operation: &str, payload: Value) { self.request("campus.evaluation.write", operation, payload); }
}

fn handle_ui(app: &mut App, event: &Value) {
    let id = event.get("controlId").and_then(Value::as_str).unwrap_or("");
    let action = event.get("action").and_then(Value::as_str).unwrap_or("");
    let value = event.get("value");
    if app.waiting_request.is_some() || app.submit_pending { return; }
    if app.result_unknown && id != "query-tasks" && id != "back" && !id.starts_with("expand-course:") { return; }
    match (id, action) {
        ("query-tasks", "click") => refresh_tasks(app),
        ("back", "click") => app.expanded=None,
        ("show-ratings", "click") => app.show_ratings=true,
        ("close-ratings", "click") => app.show_ratings=false,
        _ if id.starts_with("rating:") && action == "click" => {
            if let Some(rate)=id.strip_prefix("rating:").and_then(|x|x.parse::<u8>().ok()).filter(|x|matches!(x,20|40|60|80|100)) { apply_rating(app,rate); }
            app.show_ratings=false;
        }
        ("select-all", "change") => {
            let pending=app.courses.iter().filter(|c|!submitted(c)).filter_map(course_id).collect::<Vec<_>>();
            if value.and_then(Value::as_bool)==Some(true) { for id in pending { if !app.selected.contains(&id) { app.selected.push(id); } } }
            else { app.selected.retain(|id| !app.courses.iter().any(|c|course_id(c).as_deref()==Some(id.as_str())&&!submitted(c))); }
        }
        ("stage", "click") => begin_batch(app,true),
        ("submit", "click") if !app.stage_only => begin_batch(app,false),
        _ if id.starts_with("toggle-course:") && action == "change" => {
            let cid = &id["toggle-course:".len()..];
            if !app.courses.iter().any(|c| c["id"]==cid && !submitted(c)) { return; }
            if value.and_then(Value::as_bool)==Some(true) { if !app.selected.iter().any(|v| v == cid) { app.selected.push(cid.to_owned()); } }
            else { app.selected.retain(|v| v != cid); }
        }
        _ if id.starts_with("expand-course:") && action == "click" => {
            let cid = &id["expand-course:".len()..];
            if app.courses.iter().any(|c|c["id"]==cid) { app.expanded=Some(cid.into()); }
        }
        _ if id.starts_with("dimension:") && action == "change" => {
            let Some(cid)=app.expanded.clone() else { return };
            let Some(course)=app.courses.iter().find(|c|c["id"]==cid && !submitted(c)) else { return };
            let did=&id["dimension:".len()..];
            let Some(dim)=dimensions(course).find(|d| d["id"]==did) else { return };
            let Some(text)=value.and_then(Value::as_str) else { return };
            let Some(choices)=dim["choices"].as_array() else { return };
            let answer=if choices.is_empty() || text.is_empty() { json!(text) } else {
                let Some(choice)=choices.iter().find(|c|c.get("code").and_then(code_label).as_deref()==Some(text)) else {return};
                choice["code"].clone()
            };
            app.drafts.entry(cid).or_insert_with(||json!({"dimensions":{}}))["dimensions"][did]=answer;
        }
        _ => {}
    }
}

fn dimensions(course: &Value) -> impl Iterator<Item=&Value> { course["dimensions"].as_array().into_iter().flatten() }
fn submitted(course: &Value) -> bool { course["submitted"].as_bool()==Some(true) }
fn present(value: &Value) -> bool { code_label(value).is_some_and(|x|!x.trim().is_empty()) }
fn status(course: &Value) -> &'static str {
    if submitted(course) { "已提交" }
    else if course["staged"].as_bool()==Some(true) || dimensions(course).any(|d|present(&d["current"]["choice"]) || present(&d["current"]["text"])) { "已暂存" }
    else { "待评价" }
}
fn apply_rating(app: &mut App, rate: u8) {
    let mut edits=Vec::new(); let mut skipped=0;
    for course in &app.courses {
        let Some(cid)=course_id(course) else { continue };
        if submitted(course) || !app.selected.contains(&cid) { continue; }
        for dim in dimensions(course) {
            let Some(did)=dim["id"].as_str() else {continue};
            let Some(choices)=dim["choices"].as_array().filter(|x|!x.is_empty()) else { continue };
            let weighted=choices.iter().filter(|c| code_label(&c["weight"]).and_then(|x|x.trim().parse::<f64>().ok())==Some(f64::from(rate))).collect::<Vec<_>>();
            let choice=if weighted.len()==1 { weighted.first().copied() } else {
                // Some school dimensions have equal or missing weights. Their canonical option order
                // is authoritative; explicit high-score labels disambiguate reversed school order.
                let highest=choices.iter().position(|c| code_label(&c["label"]).is_some_and(|s|s.contains("非常愿意")));
                let ordinal=(rate/20).saturating_sub(1) as usize;
                let rank=(ordinal*(choices.len()-1)+2)/4;
                let index=if let Some(high)=highest { if high==0 { choices.len()-1-rank } else { rank } }
                    else if choices.len()==5 { choices.len()-1-rank }
                    else { rank };
                choices.get(index)
            };
            if let Some(choice)=choice { edits.push((cid.clone(),did.to_owned(),choice["code"].clone())); } else { skipped+=1; }
        }
    }
    app.notice=format!("{} 项已改为 {rate}%。",edits.len());
    if skipped>0 { app.notice.push_str(&format!("{skipped} 项未改，保留原评分。")); }
    app.tone=if skipped>0 {"warning"} else {"success"};
    for (cid,did,answer) in edits { app.drafts.entry(cid).or_insert_with(||json!({"dimensions":{}}))["dimensions"][did]=answer; }
}

fn begin_batch(app: &mut App, stage_action: bool) {
    if app.selected.is_empty() { return; }
    if let Some(missing)=missing_required(app) { app.notice=format!("请填写必填项：{missing}。"); app.tone="warning"; return; }
    if app.selected.iter().any(|cid| !app.drafts.get(cid).and_then(|d|d["dimensions"].as_object()).is_some_and(|d|d.values().any(present))) {
        app.notice="每门所选课程至少填写一项。".into(); app.tone="warning"; return;
    }
    app.stage_action=stage_action;
    app.staged.clear(); app.finished_tasks.clear(); app.submit_pending=true;
    app.next_batch+=1; app.batch_id=format!("evaluation-batch-{}-{}",app.batch_nonce,app.next_batch);
    stage_next(app);
}
fn scope_for(app: &App,cid:&str) -> Option<(String,Vec<String>)> {
    let task=app.courses.iter().find(|c|c["id"]==cid)?["taskId"].as_str()?.to_owned();
    let scope=app.courses.iter().filter(|c|c["taskId"]==task).filter_map(course_id).filter(|id|app.selected.contains(id)).collect();
    Some((task,scope))
}
fn refresh_tasks(app:&mut App) {
    app.tasks.clear(); app.courses.clear(); app.selected.clear(); app.drafts.clear(); app.expanded=None;
    app.staged.clear(); app.finished_tasks.clear(); app.result_unknown=false;
    app.load_index=0; app.submit_pending=false; app.in_flight_final=false; app.in_flight_course=None;
    app.notice="正在查询评教状态…".into(); app.tone="info";
    app.read("listTasks",json!({"xnxq":app.xnxq,"pjfs":app.pjfs}));
}
fn finish_stage_only(app:&mut App) {
    refresh_tasks(app);
}
fn stage_next(app:&mut App) {
    if let Some(cid)=app.selected.iter().find(|id|!app.staged.contains(id)).cloned() {
        let Some((task,scope))=scope_for(app,&cid) else { app.submit_pending=false; return };
        let answer=app.drafts.get(&cid).cloned().unwrap_or_else(||json!({"dimensions":{}}));
        app.notice=format!("正在暂存 {}/{} 门…",app.staged.len()+1,app.selected.len()); app.tone="info";
        app.in_flight_course=Some(cid.clone());
        app.write("stageCourseEvaluation",json!({"taskId":task,"courseId":cid,"courseIds":scope,"evaluation":answer,"batchId":app.batch_id}));
        return;
    }
    if app.stage_only || app.stage_action { finish_stage_only(app); return; }
    if let Some((task,scope))=app.selected.iter().filter_map(|id|scope_for(app,id)).find(|(task,_)|!app.finished_tasks.contains(task)) {
        app.notice="已暂存，等待确认最终提交…".into(); app.tone="info";
        app.in_flight_final=true; app.selected_task=Some(task.clone());
        app.write("submitEvaluationTask",json!({"taskId":task,"courseIds":scope,"batchId":app.batch_id}));
    } else {
        app.submit_pending=false; app.selected.clear();
        app.notice="学校已确认提交。".into(); app.tone="success";
    }
}
fn load_next(app:&mut App) {
    while let Some(task)=app.tasks.get(app.load_index) {
        app.load_index+=1;
        let Some(id)=task["id"].as_str().map(str::to_owned) else {continue};
        let mode=code_label(&task["pjfs"]).filter(|v|!v.is_empty()).unwrap_or_else(||app.pjfs.clone());
        app.selected_task=Some(id.clone());
        app.read("getTaskDetails",json!({"taskId":id,"xnxq":app.xnxq,"pjfs":mode}));
        return;
    }
    app.selected_task=None;
    app.notice=if app.courses.is_empty(){"本学期未查到评价课程。".into()}else{String::new()};
    app.tone="info";
}
fn handle_result(app:&mut App,msg:&Value) {
    if app.waiting_request.as_deref()!=msg["requestId"].as_str() {return;}
    app.waiting_request=None;
    if msg["ok"].as_bool()!=Some(true) {
        let was_write=app.submit_pending;
        let cancelled=msg.pointer("/error/code").and_then(Value::as_str)==Some("USER_CANCELLED");
        let write_stage=if app.in_flight_final {Some("提交")} else if app.in_flight_course.is_some() {Some("暂存")} else {None};
        app.in_flight_course=None; app.in_flight_final=false; app.submit_pending=false;
        if is_unknown_write_result(msg) {
            app.result_unknown=true;
            app.notice=unknown_write_notice(write_stage); app.tone="error";
        } else {
            app.notice=msg.pointer("/error/message").and_then(Value::as_str).unwrap_or("操作失败。").into();
            app.tone=if cancelled {"warning"}else{"error"};
            if was_write && !app.staged.is_empty() { append_staged_count(&mut app.notice, app.staged.len()); }
            if !was_write { app.courses.clear(); app.selected.clear(); app.drafts.clear(); }
        }
        return;
    }
    let value=&msg["value"];
    if app.submit_pending {
        if app.in_flight_final {
            if value["status"]!="submitted" {app.result_unknown=true;app.submit_pending=false;app.in_flight_final=false;app.notice=unknown_write_notice(Some("提交"));return;}
            app.in_flight_final=false;
            if let Some(task)=app.selected_task.clone() {
                for course in &mut app.courses { if course["taskId"]==task && course_id(course).is_some_and(|id|app.selected.contains(&id)) { course["submitted"]=json!(true); } }
                app.finished_tasks.push(task);
            }
        } else if let Some(cid)=app.in_flight_course.take() {
            if value["status"]!="staged" {app.result_unknown=true;app.submit_pending=false;app.notice=unknown_write_notice(Some("暂存"));return;}
            if let Some(course)=app.courses.iter_mut().find(|c|c["id"]==cid) {course["staged"]=json!(true);}
            app.staged.push(cid);
        }
        stage_next(app); return;
    }
    if let Some(tasks)=value["tasks"].as_array() {
        app.tasks=tasks.clone(); app.load_index=0; load_next(app);
    } else if let Some(courses)=value["courses"].as_array() {
        for mut course in courses.iter().cloned() {
            let Some(cid)=course_id(&course) else {continue};
            if app.courses.iter().any(|c|c["id"]==cid) { continue; }
            course["taskId"]=json!(app.selected_task);
            let answers=dimensions(&course).filter_map(|d| {
                let id=d["id"].as_str()?;
                let answer=if d["choices"].as_array().is_some_and(|xs|!xs.is_empty()) {&d["current"]["choice"]} else {&d["current"]["text"]};
                if !present(answer) {return None}
                Some((id.to_owned(),answer.clone()))
            }).collect::<serde_json::Map<_,_>>();
            app.drafts.insert(cid,json!({"dimensions":answers}));
            app.courses.push(course);
        }
        load_next(app);
    }
}
fn append_staged_count(notice: &mut String, count: usize) {
    let counted=format!("此前已在学校暂存 {count} 门课程。");
    if notice.contains(&counted) { return; }
    // Both current and older hosts can report prior writes on cancellation.
    for suffix in ["之前暂存的课程不会撤回。", "；此前已确认暂存的课程仍可能已写入学校。"] {
        if let Some(prefix)=notice.strip_suffix(suffix) { notice.truncate(prefix.len()); break; }
    }
    if !notice.is_empty() && !notice.ends_with(['。','！','？','.','!','?']) { notice.push('。'); }
    notice.push_str(&counted);
}
fn unknown_write_notice(stage: Option<&str>) -> String {
    let summary=stage.map_or_else(||"评教结果未确认。".into(), |stage|format!("学校未确认{stage}结果。"));
    summary + "请先到学校评教平台核对，不要重复操作。"
}
fn is_unknown_write_result(msg: &Value) -> bool {
    let code = msg.pointer("/error/code").and_then(Value::as_str).unwrap_or("");
    let message = msg.pointer("/error/message").and_then(Value::as_str).unwrap_or("");
    code.starts_with("evaluation-write-result-unknown") || message.starts_with("evaluation-write-result-unknown")
}
fn course_id(course: &Value) -> Option<String> { course.get("id").and_then(Value::as_str).map(str::to_owned) }
fn code_label(value: &Value) -> Option<String> { match value { Value::String(s) => Some(s.clone()), Value::Number(n) => Some(n.to_string()), Value::Bool(b) => Some(b.to_string()), _ => None } }
fn missing_required(app: &App) -> Option<String> {
    for cid in &app.selected {
        let course=app.courses.iter().find(|course| course_id(course).as_deref()==Some(cid.as_str()))?;
        let Some(dimensions)=course.get("dimensions").and_then(Value::as_array) else { continue };
        for dimension in dimensions {
            if dimension.get("required").and_then(Value::as_bool)!=Some(true) { continue; }
            let Some(id)=dimension.get("id").and_then(Value::as_str) else { continue };
            let selected=app.drafts.get(cid).and_then(|d|d.get("dimensions")).and_then(|d|d.get(id));
            if selected.is_none() || selected.is_some_and(|v| v.as_str().is_some_and(|s|s.trim().is_empty())) { return dimension.get("title").and_then(Value::as_str).map(str::to_owned).or_else(||Some("必填维度".into())); }
        }
    }
    None
}
#[cfg(test)]
fn emit_json(_: Value) {}

#[cfg(not(test))]
fn emit_json(value: Value) {
    let Ok(bytes)=serde_json::to_vec(&value) else { return; };
    let ptr=alloc(bytes.len() as u32); if ptr==0 { return; }
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(),ptr as *mut u8,bytes.len()); let _ = write_output(ptr,bytes.len() as u32); emit(ptr,bytes.len() as u32); }
}
fn view_payload(title: &str, nodes: Vec<Value>) -> Value {
    json!({"protocol":1,"type":"plugin.view","view":{"protocol":1,"title":title,"showTitle":false,"nodes":nodes}})
}
fn emit_view(title: &str, nodes: Vec<Value>) { emit_json(view_payload(title, nodes)); }
fn render() {
    let Ok(state)=APP.lock() else { return; };
    let Some(app)=state.as_ref() else { return; };
    emit_view("湖南大学期终评教",view_nodes(app));
}

fn view_nodes(app:&App)->Vec<Value> {
    let mut nodes=vec![];
    if !app.notice.is_empty() { nodes.push(json!({"type":"notice","tone":app.tone,"text":app.notice})); }
    if app.stage_only { nodes.push(json!({"type":"notice","tone":"warning","text":"测试模式：允许逐门暂存，绝不执行任务最终提交；暂存不能撤销。只勾选本次要暂存的课程，并至少修改一个评价项。"})); }
    let busy=app.submit_pending || app.waiting_request.is_some();
    if let Some(course)=app.expanded.as_ref().and_then(|id|app.courses.iter().find(|c|c["id"]==id.as_str())) {
        let cid=course_id(course).unwrap_or_default();
        nodes.push(json!({"type":"button","id":"back","label":"返回课程列表","action":"click"}));
        nodes.push(json!({"type":"heading","level":2,"text":course["title"]}));
        for d in dimensions(course) {
            let Some(did)=d["id"].as_str() else {continue};
            let label=d["title"].as_str().unwrap_or("评价维度");
            let current=app.drafts.get(&cid).and_then(|v|v["dimensions"].get(did)).and_then(code_label).unwrap_or_default();
            if submitted(course) && d["choices"].as_array().is_none_or(|v|v.is_empty()) {
                nodes.push(json!({"type":"text","text":format!("{label}：{}",if current.is_empty(){"—"}else{&current})}));
            } else if d["choices"].as_array().is_none_or(|v|v.is_empty()) {
                nodes.push(json!({"type":"field","id":format!("dimension:{did}"),"label":label,"value":current,"multiline":true,"disabled":busy||app.result_unknown}));
            } else {
                let options=d["choices"].as_array().into_iter().flatten().filter_map(|o|Some(json!({"value":code_label(&o["code"])? ,"label":o["label"].as_str()?}))).collect::<Vec<_>>();
                nodes.push(json!({"type":"select","appearance":"tiles","id":format!("dimension:{did}"),"label":label,"value":current,"options":options,"disabled":submitted(course)||busy||app.result_unknown}));
            }
        }
        return nodes;
    }
    nodes.push(json!({"type":"button","id":"query-tasks","label":"重新查询","action":"click","disabled":busy}));
    if !app.courses.is_empty() {
        let rows=app.courses.iter().enumerate().filter_map(|(index,course)| {
            let id=course_id(course)?;
            let display=|key| code_label(&course[key]).filter(|s|!s.trim().is_empty()).unwrap_or_else(||"—".into());
            Some(json!({"id":id,"cells":[code_label(&course["serial"]).filter(|x|!x.is_empty()).unwrap_or_else(||(index+1).to_string()),display("title"),display("teacher"),display("totalScore"),status(course)],
            "selection":{"id":format!("toggle-course:{id}"),"checked":!submitted(course)&&app.selected.contains(&id),"disabled":busy||submitted(course)||app.result_unknown},
            "action":{"id":format!("expand-course:{id}"),"label":if submitted(course){"详情"}else{"修改"},"disabled":busy}}))
        }).collect::<Vec<_>>();
        let pending=app.courses.iter().filter(|c|!submitted(c)).filter_map(course_id).collect::<Vec<_>>();
        let all_selected=!pending.is_empty() && pending.iter().all(|id|app.selected.contains(id));
        let some_selected=pending.iter().any(|id|app.selected.contains(id));
        for (chunk_index,chunk) in rows.chunks(200).enumerate() {
            let mut table=json!({"type":"table","headers":["序号","课程名称","授课教师","总评分","状态","操作"],"rows":chunk});
            if chunk_index==0 { table["selectAll"]=json!({"id":"select-all","checked":all_selected,"indeterminate":some_selected&&!all_selected,"disabled":busy||app.result_unknown||pending.is_empty()}); }
            nodes.push(table);
        }
        let locked=busy||app.selected.is_empty()||app.result_unknown;
        let buttons=vec![20,40,60,80,100].into_iter().map(|rate|json!({"type":"button","id":format!("rating:{rate}"),"label":format!("{rate}%"),"action":"click","disabled":locked})).collect::<Vec<_>>();
        nodes.push(json!({"type":"actions","items":[{"type":"button","id":"show-ratings","label":"批量改为","action":"click","disabled":locked},{"type":"button","id":"stage","label":"暂存","action":"click","disabled":locked},{"type":"button","id":"submit","label":"提交","action":"click","disabled":locked||app.stage_only}]}));
        if app.show_ratings { nodes.push(json!({"type":"dialog","title":"批量改为","closeId":"close-ratings","items":buttons})); }
    }
    nodes
}


#[cfg(test)]
mod tests {
    use super::*;

    fn stage_only_app() -> App {
        App {
            stage_only: true,
            selected: vec!["course-1".into()],
            staged: vec!["course-1".into()],
            selected_task: Some("task-1".into()),
            submit_pending: true,
            tone: "info",
            ..App::default()
        }
    }

    fn sample(id:&str, task:&str, done:bool) -> Value {
        json!({"id":id,"taskId":task,"title":id,"submitted":done,"dimensions":[
            {"id":"choice","title":"维度","required":true,"choices":[{"code":"同意","weight":"80"},{"code":"不同意","weight":20}]},
            {"id":"text","title":"文字","choices":[]}
        ]})
    }

    #[test]
    fn emitted_view_declares_title_hidden() {
        let payload = view_payload("湖南大学期终评教", vec![]);
        assert_eq!(payload["type"], "plugin.view");
        assert_eq!(payload["view"]["title"], "湖南大学期终评教");
        assert_eq!(payload["view"]["showTitle"], false);
    }

    #[test]
    fn batch_selection_header_applies_across_chunks_to_pending_only() {
        let mut app=App {courses:(0..201).map(|i|sample(&format!("c{i}"),"t",i==200)).collect(),..Default::default()};
        handle_ui(&mut app,&json!({"controlId":"select-all","action":"change","value":true}));
        assert_eq!(app.selected.len(),200);
        let tables=view_nodes(&app).into_iter().filter(|n|n["type"]=="table").collect::<Vec<_>>();
        assert_eq!(tables.len(),2);
        assert_eq!(tables[0]["selectAll"]["checked"],true);
        assert!(tables[1].get("selectAll").is_none());
        assert_eq!(tables[0]["rows"][0]["action"]["label"],"修改");
        handle_ui(&mut app,&json!({"controlId":"select-all","action":"change","value":false}));
        assert!(app.selected.is_empty());
    }

    #[test]
    fn batch_rating_uses_unique_weights_then_order_fallback_and_never_edits_text() {
        let mut course=sample("a","t",false);
        course["dimensions"]=json!([
            {"id":"unique","choices":[{"code":"low","label":"一般","weight":20},{"code":"high","label":"非常愿意","weight":80}]},
            {"id":"degenerate","choices":[{"code":"high","label":"非常愿意","weight":0},{"code":"middle","label":"一般","weight":0}]},
            {"id":"free","choices":[]}
        ]);
        let mut app=App {courses:vec![course],selected:vec!["a".into()],..Default::default()};
        apply_rating(&mut app,80);
        assert_eq!(app.notice,"2 项已改为 80%。");
        assert_eq!(app.drafts["a"]["dimensions"]["unique"],"high");
        assert_eq!(app.drafts["a"]["dimensions"]["degenerate"],"high");
        assert!(app.drafts["a"]["dimensions"].get("free").is_none());
    }

    #[test]
    fn batch_rating_toolbar_dialog_and_close_follow_component_schema() {
        let mut app=App {courses:vec![sample("a","t",false)],selected:vec!["a".into()],..Default::default()};
        let nodes=view_nodes(&app);
        let toolbar=nodes.iter().find(|n|n["type"]=="actions").unwrap();
        assert_eq!(toolbar["items"][0]["id"],"show-ratings");
        handle_ui(&mut app,&json!({"controlId":"show-ratings","action":"click"}));
        let dialog=view_nodes(&app).into_iter().find(|n|n["type"]=="dialog").unwrap();
        assert_eq!(dialog["title"],"批量改为");
        assert_eq!(dialog["closeId"],"close-ratings");
        assert!(dialog["items"].as_array().unwrap().iter().any(|item|item["id"]=="rating:20"&&item["action"]=="click"));
        handle_ui(&mut app,&json!({"controlId":"close-ratings","action":"click"}));
        assert!(!app.show_ratings);
    }

    #[test]
    fn batch_rating_only_edits_selected_pending_courses_and_keeps_status() {
        let mut app=App {courses:vec![sample("a","t",false),sample("b","t",true),sample("c","t",false)],selected:vec!["a".into(),"b".into()],..Default::default()};
        apply_rating(&mut app,80);
        assert_eq!(app.drafts["a"]["dimensions"]["choice"],"同意");
        assert_eq!(app.drafts.len(),1);
        let view=view_nodes(&app);
        let table=view.iter().find(|n|n["type"]=="table").unwrap();
        assert_eq!(table["headers"], json!(["序号","课程名称","授课教师","总评分","状态","操作"]));
        assert_eq!(table["rows"][0]["cells"][4],"待评价");
        assert_eq!(table["rows"][1]["action"]["label"],"详情");
        assert_eq!(table["rows"][1]["selection"]["checked"],false);
        handle_ui(&mut app,&json!({"controlId":"expand-course:b","action":"click"}));
        assert!(view_nodes(&app).iter().any(|n|n["type"]=="heading"));
        assert!(!view_nodes(&app).iter().any(|n|n["type"]=="field"));
        assert!(view_nodes(&app).iter().filter(|n|n["type"]=="select").all(|n|n["appearance"]=="tiles" && n["disabled"]==true));
    }

    fn response(app:&mut App, data:Value) {
        let request=app.waiting_request.clone().unwrap();
        handle_result(app,&json!({"requestId":request,"ok":true,"value":data}));
    }

    #[test]
    fn query_notices_include_progress_empty_and_failure_but_not_success_with_courses() {
        let mut app=App::default();
        handle_ui(&mut app,&json!({"controlId":"query-tasks","action":"click"}));
        assert_eq!(view_nodes(&app)[0]["text"],"正在查询评教状态…");
        response(&mut app,json!({"tasks":[{"id":"t"}]}));
        response(&mut app,json!({"courses":[sample("a","t",false)]}));
        assert!(!view_nodes(&app).iter().any(|n|n["type"]=="notice"));
        handle_ui(&mut app,&json!({"controlId":"expand-course:a","action":"click"}));
        assert!(!view_nodes(&app).iter().any(|n|n["type"]=="notice"));
        refresh_tasks(&mut app);
        response(&mut app,json!({"tasks":[]}));
        assert_eq!(view_nodes(&app)[0]["text"],"本学期未查到评价课程。");
        refresh_tasks(&mut app);
        let request=app.waiting_request.clone().unwrap();
        handle_result(&mut app,&json!({"requestId":request,"ok":false,"error":{"message":"查询失败。"}}));
        assert_eq!(view_nodes(&app)[0]["text"],"查询失败。");
    }

    #[test]
    fn batch_validation_shows_missing_dimensions_and_missing_answers() {
        let mut app=App {courses:vec![sample("a","t",false)],selected:vec!["a".into()],..Default::default()};
        begin_batch(&mut app,true);
        assert_eq!(app.notice,"请填写必填项：维度。");
        assert!(app.waiting_request.is_none());
        app.courses[0]["dimensions"][0]["required"]=json!(false);
        begin_batch(&mut app,false);
        assert_eq!(app.notice,"每门所选课程至少填写一项。");
        assert!(app.waiting_request.is_none());
    }

    #[test]
    fn auto_reads_each_task_and_submits_only_after_all_stages() {
        let mut app=App {waiting_request:Some("eval-0".into()),..Default::default()};
        response(&mut app,json!({"tasks":[{"id":"t"},{"id":"u"}]}));
        response(&mut app,json!({"courses":[sample("a","t",false)]}));
        response(&mut app,json!({"courses":[sample("b","u",false)]}));
        assert!(app.selected.is_empty());
        app.selected=vec!["a".into(),"b".into()];
        apply_rating(&mut app,80);
        begin_batch(&mut app,false);
        assert_eq!(app.notice,"正在暂存 1/2 门…");
        assert_eq!(app.in_flight_course.as_deref(),Some("a"));
        response(&mut app,json!({"status":"staged"}));
        assert_eq!(app.notice,"正在暂存 2/2 门…");
        assert_eq!(app.in_flight_course.as_deref(),Some("b"));
        assert!(!app.in_flight_final);
        response(&mut app,json!({"status":"staged"}));
        assert!(app.in_flight_final);
        assert_eq!(app.notice,"已暂存，等待确认最终提交…");
        response(&mut app,json!({"status":"submitted"}));
        assert!(submitted(&app.courses[0]));
        assert!(!submitted(&app.courses[1]));
        assert_eq!(app.notice,"已暂存，等待确认最终提交…");
        response(&mut app,json!({"status":"submitted"}));
        assert!(app.courses.iter().all(submitted));
        assert!(!app.submit_pending);
        assert_eq!(app.notice,"学校已确认提交。");
    }

    #[test]
    fn stage_only_finishes_without_task_submission() {
        let mut app = stage_only_app();
        stage_next(&mut app);
        assert!(!app.submit_pending);
        assert!(!app.in_flight_final);
        assert_eq!(app.notice, "正在查询评教状态…");
        assert!(app.staged.is_empty());
        assert!(app.selected.is_empty());
    }

    #[test]
    fn unknown_write_result_locks_batch_and_retry() {
        let mut app = stage_only_app();
        app.waiting_request = Some("eval-1".into());
        app.in_flight_course = Some("course-2".into());
        let result = json!({
            "requestId":"eval-1", "ok":false,
            "error":{"code":"evaluation-write-result-unknown:timeout","message":"timeout"}
        });
        handle_result(&mut app, &result);
        assert!(app.result_unknown);
        assert!(!app.submit_pending);
        assert_eq!(app.notice, "学校未确认暂存结果。请先到学校评教平台核对，不要重复操作。");
        handle_ui(&mut app,&json!({"controlId":"stage","action":"click"}));
        assert!(app.waiting_request.is_none());
        assert_eq!(app.staged, ["course-1"]);
    }

    #[test]
    fn unknown_results_use_the_active_stage_or_a_generic_notice() {
        for (in_flight_final,in_flight_course,summary) in [
            (true,None,"学校未确认提交结果。"),
            (false,None,"评教结果未确认。"),
        ] {
            let mut app=App {in_flight_final,in_flight_course,waiting_request:Some("eval-1".into()),..stage_only_app()};
            handle_result(&mut app,&json!({"requestId":"eval-1","ok":false,"error":{"message":"evaluation-write-result-unknown: timeout"}}));
            assert!(app.result_unknown);
            assert_eq!(app.notice,format!("{summary}请先到学校评教平台核对，不要重复操作。"));
        }
        for (in_flight_final,in_flight_course,summary) in [
            (true,None,"学校未确认提交结果。"),
            (false,Some("course-2".into()),"学校未确认暂存结果。"),
        ] {
            let mut app=App {in_flight_final,in_flight_course,waiting_request:Some("eval-1".into()),..stage_only_app()};
            response(&mut app,json!({"status":"unexpected"}));
            assert!(app.result_unknown);
            assert!(!app.submit_pending);
            assert_eq!(app.notice,format!("{summary}请先到学校评教平台核对，不要重复操作。"));
        }
    }

    #[test]
    fn deterministic_final_submit_error_keeps_batch_retryable() {
        let mut app = stage_only_app();
        app.stage_only = false;
        app.in_flight_final = true;
        app.waiting_request = Some("eval-1".into());
        let result = json!({
            "requestId":"eval-1", "ok":false,
            "error":{"code":"eval-submit:batch","message":"批次校验失败"}
        });
        handle_result(&mut app, &result);
        assert!(!app.result_unknown);
        assert!(!app.submit_pending);
        assert_eq!(app.notice,"批次校验失败。此前已在学校暂存 1 门课程。");
        assert_eq!(app.staged, ["course-1"]);
    }
    #[test]
    fn unknown_result_prefix_in_message_is_recognized() {
        assert!(is_unknown_write_result(&json!({"error":{"message":"evaluation-write-result-unknown: connection lost"}})));
        assert!(!is_unknown_write_result(&json!({"error":{"code":"validation-error"}})));
    }

    #[test]
    fn cancellation_preserves_successful_stage_count() {
        for (message,expected) in [
            ("已取消本课程暂存。之前暂存的课程不会撤回。", "已取消本课程暂存。此前已在学校暂存 1 门课程。"),
            ("你取消了本课程暂存；此前已确认暂存的课程仍可能已写入学校。", "你取消了本课程暂存。此前已在学校暂存 1 门课程。"),
            ("已取消本课程暂存。此前已在学校暂存 1 门课程。", "已取消本课程暂存。此前已在学校暂存 1 门课程。"),
        ] {
            let mut app=App {waiting_request:Some("eval-1".into()),..stage_only_app()};
            let result=json!({"requestId":"eval-1","ok":false,"error":{"code":"USER_CANCELLED","message":message}});
            handle_result(&mut app,&result);
            assert!(!app.submit_pending);
            assert_eq!(app.staged.len(),1);
            assert_eq!(app.notice,expected);
        }
        let mut app=App {waiting_request:Some("eval-1".into()),staged:vec![],..stage_only_app()};
        let message="已取消本课程暂存。之前暂存的课程不会撤回。";
        handle_result(&mut app,&json!({"requestId":"eval-1","ok":false,"error":{"code":"USER_CANCELLED","message":message}}));
        assert_eq!(app.notice,message);
    }
}
