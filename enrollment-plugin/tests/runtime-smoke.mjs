import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

const wasmPath = process.argv[2];
if (!wasmPath) throw new Error('Usage: node runtime-smoke.mjs <weihuda_enrollment_plugin.wasm>');

const encoder = new TextEncoder();
const decoder = new TextDecoder();
const messages = [];
let wasm;

const {instance} = await WebAssembly.instantiate(readFileSync(wasmPath), {
  whuda_host: {
    emit(ptr, size) {
      messages.push(JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, ptr, size))));
    },
    read_input() {
      return 0;
    },
    write_output(_ptr, size) {
      return size;
    },
  },
});
wasm = instance.exports;

function dispatch(event) {
  const data = encoder.encode(JSON.stringify({protocol: 1, ...event}));
  const ptr = wasm.alloc(data.length);
  new Uint8Array(wasm.memory.buffer, ptr, data.length).set(data);
  wasm.on_host_message(ptr, data.length);
}

const result = (requestId, value) => dispatch({type: 'host.capability.result', requestId, ok: true, value});
const ui = (controlId, action, value) => dispatch({type: 'host.ui.event', controlId, action, value});
const view = () => messages.findLast(message => message.type === 'plugin.view').view;
const allNodes = () => view().nodes.flatMap(item =>
  item.type === 'panels' ? item.panels.flatMap(panel => panel.items) : [item]);
const node = id => allNodes().find(item => item.id === id);
const request = operation => messages.findLast(message => message.operation === operation);

wasm.plugin_start();
assert.equal(messages[0].type, 'plugin.ready');
assert.ok(request('loadDraft'));
assert.ok(request('getState'));
result('load', null);
dispatch({type: 'host.capability.changed', capability: 'campus.enrollment.read'});
result('state', {phase: 'idle', rows: []});

const panels = () => view().nodes[0].panels;
assert.deepEqual(panels().map(panel => panel.title), ['优先列表', '执行设置']);
assert.equal(panels()[0].count, 0);
assert.match(node('section-input').description, /通知单编号/);
assert.match(node('section-input').placeholder, /TB001WY24Ⅱ-576/);
assert.equal(node('opening').label, '选课系统开放时间');
assert.equal(node('add-sections').appearance, 'primary');
assert.equal(node('add-sections').disabled, false);
assert.equal(node('confirm-plan').appearance, 'primary');
assert.equal(node('confirm-plan').fullWidth, true);
assert.equal(node('confirm-plan').disabled, true);
ui('add-sections', 'click');
assert.ok(allNodes().some(item => item.text === '请输入完整教学班编号，例如 TB001WY24Ⅱ-576。'));
assert.equal(request('saveDraft'), undefined);
ui('section-input', 'change', 'TB001WY24Ⅱ-01，TB001WY24Ⅱ-01 TB001WY24Ⅱ-02\nTB002WY24Ⅱ-01');
ui('add-sections', 'click');
result('save', null);
assert.deepEqual(node('course-list').items.map(item => item.id), ['TB001WY24Ⅱ-01', 'TB001WY24Ⅱ-02', 'TB002WY24Ⅱ-01']);
assert.equal(panels()[0].count, 3);

const limitNotice = () => allNodes().some(item => item.text === '备注已达到 25 字上限。');
ui('course-list', 'note', {id: 'TB001WY24Ⅱ-02', note: '中'.repeat(25)});
assert.equal(limitNotice(), true);
ui('course-list', 'note', {id: 'TB001WY24Ⅱ-02', note: '中'.repeat(24)});
assert.equal(limitNotice(), false);
ui('course-list', 'note', {id: 'TB001WY24Ⅱ-02', note: '中'.repeat(26)});
assert.equal(limitNotice(), true);
ui('course-list', 'move', {id: 'TB002WY24Ⅱ-01', to: 0});
result('save', null);
result('save', null);
assert.deepEqual(request('saveDraft').payload.value.sections, [
  {id: 'TB002WY24Ⅱ-01', note: ''},
  {id: 'TB001WY24Ⅱ-01', note: ''},
  {id: 'TB001WY24Ⅱ-02', note: '中'.repeat(25)},
]);

const local = '2030-01-02T08:00';
const epochMs = Date.parse('2030-01-02T00:00Z');
const endMs = epochMs + 300_000;
ui('verify-login', 'click');
assert.ok(request('verifyLogin'));
result('verify', {message: '合成登录成功。', selectedCount: null, roundEndsAt: null});
assert.ok(view().nodes.some(item => item.text === '暂无法读取已选结果。'));
result('state', {phase: 'idle', rows: []});
ui('verify-login', 'click');
result('verify', {message: '合成登录成功。', selectedCount: 0, roundEndsAt: endMs});
assert.ok(view().nodes.some(item => item.text === '本人已选 0 个教学班。'));
assert.ok(view().nodes.some(item => item.label === '学校选课轮次结束时间' && item.epochMs === endMs));
result('state', {phase: 'idle', rows: []});

ui('opening', 'change', {local, epochMs: null});
result('save', null);
assert.equal(node('confirm-plan').disabled, true);
ui('opening', 'change', {local, epochMs});
assert.equal(node('confirm-plan').disabled, true);
result('save', null);
ui('confirm-plan', 'click');
assert.deepEqual(request('confirmPlan').payload, {
  sections: ['TB002WY24Ⅱ-01', 'TB001WY24Ⅱ-01', 'TB001WY24Ⅱ-02'],
  startMs: epochMs,
});
result('confirm', {phase: 'waiting', rows: [], startMs: epochMs, endMs});
assert.equal(node('course-list').disabled, true);
assert.ok(view().nodes.some(item => item.label === '计划最晚结束时间' && item.epochMs === endMs));
result('state', {
  phase: 'stopped',
  rows: [
    {id: 'TB002WY24Ⅱ-01', status: 'full'},
    {id: 'TB001WY24Ⅱ-01', status: 'credit-limit'},
    {id: 'TB001WY24Ⅱ-02', status: 'not-attempted'},
  ],
  creditLimit: 29,
  message: '学校返回学分超限。',
});
assert.ok(view().nodes.some(item => item.text?.includes('上限 29 学分')));
assert.deepEqual(view().nodes.find(item => item.type === 'table').rows.map(row => row.cells[1]), [
  '人数已满', '学分超限', '未尝试',
]);

function policy(input) {
  const data = encoder.encode(JSON.stringify(input));
  const ptr = wasm.alloc(data.length);
  new Uint8Array(wasm.memory.buffer, ptr, data.length).set(data);
  return wasm.enrollment_policy_v1(ptr, data.length);
}

const row = {remaining: '3', schedule: '周二 3-4 节{1-20周}(单周)'};
const fixture = {section: 'TB001WY24Ⅱ-02', row, selected: []};
const beforePolicy = messages.length;
assert.equal(policy(fixture), 0);
assert.equal(policy({...fixture, row: {...row, remaining: '0'}}), 1);
assert.equal(policy({...fixture, selected: [{id: 'TB001WY24Ⅱ-01', code: 'TB001WY24Ⅱ', schedule: ''}]}), 2);
assert.equal(policy({...fixture, selected: [{id: 'other', code: 'B', schedule: '星期二4节{1周}'}]}), 3);
assert.equal(policy({...fixture, selected: null}), 4);
assert.equal(policy({...fixture, row: null}), 5);
assert.equal(wasm.enrollment_policy_v1(-1, 15), 4);
assert.equal(wasm.enrollment_policy_v1(wasm.alloc(1), -1), 4);
assert.equal(messages.length, beforePolicy);
console.log('Enrollment Wasm UI fixture passed');
