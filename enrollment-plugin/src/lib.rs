#![cfg(target_arch = "wasm32")]

const MAX_MESSAGE: u32 = 1_000_000;
const READY: &str = r#"{"protocol":1,"type":"plugin.ready"}"#;
const VIEW: &str = r#"{
    "protocol": 1,
    "type": "plugin.view",
    "view": {
        "protocol": 1,
        "title": "选课助手",
        "nodes": [{
            "type": "notice",
            "tone": "info",
            "text": "请更新微湖大客户端以使用选课助手。"
        }]
    }
}"#;

#[link(wasm_import_module = "whuda_host")]
extern "C" {
    fn emit(ptr: u32, len: u32);
    fn read_input(ptr: u32, capacity: u32) -> u32;
    fn write_output(ptr: u32, len: u32) -> u32;
}

// The ABI worker delivers one host message at a time. This module ignores
// messages, so one fixed scratch buffer is sufficient for all incoming data.
static mut INPUT_BUFFER: [u8; MAX_MESSAGE as usize] = [0; MAX_MESSAGE as usize];

#[no_mangle]
pub extern "C" fn alloc(len: u32) -> u32 {
    if len == 0 || len > MAX_MESSAGE {
        return 0;
    }
    std::ptr::addr_of_mut!(INPUT_BUFFER) as u32
}

fn publish(message: &str) {
    let ptr = message.as_ptr() as u32;
    let len = message.len() as u32;
    unsafe {
        if write_output(ptr, len) == len {
            emit(ptr, len);
        }
    }
}

#[no_mangle]
pub extern "C" fn plugin_start() {
    // All three imports are mandatory in ABI v1. Zero capacity opts out of
    // receiving host context, which this static view does not use.
    unsafe { read_input(0, 0) };
    publish(READY);
    publish(VIEW);
}

#[no_mangle]
pub extern "C" fn on_host_message(_ptr: u32, _len: u32) {}
