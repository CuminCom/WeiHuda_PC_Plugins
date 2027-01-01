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
const failure = (requestId, message) => dispatch({type: 'host.capability.result', requestId, ok: false, error: {message}});
const ui = (controlId, action, value) => dispatch({type: 'host.ui.event', controlId, action, value});
const view = () => messages.findLast(message => message.type === 'plugin.view').view;
const flatten = nodes => nodes.flatMap(item => {
  if (item.type === 'panels') return item.panels.flatMap(panel => flatten(panel.items));
  if (item.type === 'actions') return flatten(item.items);
  return [item];
});
const allNodes = () => flatten(view().nodes);
const node = id => allNodes().find(item => item.id === id);
const request = operation => messages.findLast(message => message.operation === operation);
const hasText = text => allNodes().some(item => item.text === text);
const requestCount = operation => messages.filter(message => message.operation === operation).length;

wasm.plugin_start();
assert.equal(messages[0].type, 'plugin.ready');
assert.ok(request('loadDraft'));
assert.ok(request('getState'));
assert.equal(hasText('当前没有执行中的计划'), false);
failure('load', 'mock-storage-detail');
assert.equal(hasText('草稿读取失败'), true);
assert.equal(node('retry-draft').disabled, false);
assert.equal(node('add-sections').disabled, true);
assert.ok(!JSON.stringify(view()).includes('mock-storage-detail'));
ui('retry-draft', 'click');
assert.equal(node('retry-draft').disabled, true);
assert.equal(requestCount('loadDraft'), 2);
result('load', null);
assert.equal(hasText('草稿读取失败'), false);
assert.equal(node('retry-draft'), undefined);
failure('state');
assert.equal(hasText('未能读取计划状态'), true);
assert.equal(hasText('上次状态'), false);
assert.equal(hasText('当前没有执行中的计划'), false);
assert.equal(node('add-sections').disabled, true);
ui('read-state', 'click');
assert.equal(node('read-state').disabled, true);
result('state', null);
assert.equal(hasText('未能读取计划状态'), true);
assert.equal(hasText('当前没有执行中的计划'), false);
dispatch({type: 'host.capability.changed', capability: 'campus.enrollment.read'});
result('state', {phase: 'idle', rows: []});
assert.equal(hasText('未能读取计划状态'), false);
assert.equal(hasText('当前没有执行中的计划'), true);

const panels = () => view().nodes[0].panels;
assert.deepEqual(panels().map(panel => panel.title), ['优先列表', '执行设置']);
assert.equal(panels()[0].count, 0);
assert.equal(node('section-input').description, '从学校选课页面复制“通知单编号”。');
assert.equal(node('section-input').placeholder, '如 TB001WY24Ⅱ-576；每行一个或用逗号分隔');
assert.ok(!JSON.stringify(view()).includes('重复教学班自动去除'));
assert.equal(node('opening').label, '选课开放时间（本机时间）');
assert.equal(node('add-sections').appearance, 'primary');
assert.equal(node('add-sections').disabled, false);
assert.equal(node('confirm-plan').appearance, 'primary');
assert.equal(node('confirm-plan').fullWidth, true);
assert.equal(node('confirm-plan').disabled, true);
ui('add-sections', 'click');
assert.equal(hasText('请填写教学班编号。'), true);
ui('section-input', 'change', 'TB001WY24Ⅱ-01, TB001WY24Ⅱ');
ui('add-sections', 'click');
assert.equal(hasText('请输入带班次后缀的编号，如 TB001WY24Ⅱ-576。'), true);
assert.equal(node('section-input').value, 'TB001WY24Ⅱ-01, TB001WY24Ⅱ');
assert.equal(panels()[0].count, 0);
assert.equal(request('saveDraft'), undefined);
ui('section-input', 'change', 'TB001WY24Ⅱ-01，TB001WY24Ⅱ-01 TB001WY24Ⅱ-02\nTB002WY24Ⅱ-01');
ui('add-sections', 'click');
failure('save');
assert.equal(hasText('草稿保存失败'), true);
assert.equal(hasText('操作未完成，请重试。'), false);
assert.equal(node('retry-save').disabled, false);
assert.deepEqual(node('course-list').items.map(item => item.id), ['TB001WY24Ⅱ-01', 'TB001WY24Ⅱ-02', 'TB002WY24Ⅱ-01']);
ui('retry-save', 'click');
assert.equal(requestCount('saveDraft'), 2);
result('save', null);
assert.equal(hasText('草稿保存失败'), false);
assert.equal(node('retry-save'), undefined);
assert.equal(panels()[0].count, 3);
assert.equal(hasText('重复编号已跳过'), false);
assert.equal(hasText('取消计划后可排序。'), false);
assert.ok(!JSON.stringify(view()).includes('按住课程左侧的拖动手柄'));
assert.equal(hasText('关闭微湖大、退出或换号会停止后续提交。'), true);
assert.equal(hasText('实际选课结果以学校回执及本人已选记录为准。'), false);
assert.equal(hasText('请核对学校的已选记录。'), false);

const tooMany = Array.from({length: 48}, (_, index) => `X-${index + 1}`).join(',');
ui('section-input', 'change', tooMany);
ui('add-sections', 'click');
assert.equal(hasText('最多添加 50 个教学班。'), true);
assert.equal(node('section-input').value, tooMany);
assert.equal(panels()[0].count, 3);
assert.equal(requestCount('saveDraft'), 2);
ui('section-input', 'change', '');

assert.equal(node('course-list').noteLimit, 25);
ui('course-list', 'note', {id: 'TB001WY24Ⅱ-02', note: '中'.repeat(26)});
assert.equal(node('course-list').items[1].note, '中'.repeat(25));
assert.equal(hasText('备注已达到 25 字上限。'), false);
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
assert.equal(hasText('合成登录成功。'), true);
assert.equal(hasText('未能读取已选记录。'), true);
assert.equal(hasText('已选 0 个教学班。'), false);
result('state', {phase: 'idle', rows: []});
ui('verify-login', 'click');
result('verify', {message: '合成登录成功。', selectedCount: 0, roundEndsAt: endMs});
assert.equal(hasText('已选 0 个教学班。'), true);
assert.equal(hasText('未能读取已选记录。'), false);
assert.ok(view().nodes.some(item => item.label === '学校轮次结束' && item.epochMs === endMs));
result('state', {phase: 'idle', rows: []});
ui('verify-login', 'click');
failure('verify', '合成登录失败。');
assert.equal(hasText('合成登录失败。'), true);
assert.equal(hasText('已选 0 个教学班。'), false);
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
assert.equal(hasText('取消计划后可排序。'), true);
assert.equal(hasText('关闭微湖大、退出或换号会停止后续提交。'), true);
assert.equal(hasText('等待计划开始'), true);
assert.ok(view().nodes.some(item => item.label === '计划开始' && item.epochMs === epochMs));
assert.ok(view().nodes.some(item => item.label === '计划截止' && item.epochMs === endMs));
result('state', {
  phase: 'stopped',
  rows: [
    {id: 'TB002WY24Ⅱ-01', status: 'full'},
    {id: 'TB001WY24Ⅱ-01', status: 'credit-limit'},
    {id: 'TB001WY24Ⅱ-02', status: 'not-attempted'},
  ],
  creditLimit: 29.5,
  message: '学校返回学分超限。',
});
assert.equal(hasText('学校返回学分超限（上限 29.5 学分）。'), true);
assert.equal(hasText('请核对学校的已选记录。'), false);
assert.deepEqual(view().nodes.find(item => item.type === 'table').rows.map(row => row.cells[1]), [
  '人数已满', '学分超限', '未尝试',
]);

ui('read-state', 'click');
failure('state', 'mock-state-detail');
assert.equal(hasText('未能读取计划状态'), true);
assert.equal(hasText('上次状态'), true);
assert.equal(hasText('学校返回学分超限（上限 29.5 学分）。'), true);
assert.ok(view().nodes.find(item => item.type === 'table'));
assert.equal(node('read-state').disabled, false);

ui('read-state', 'click');
result('state', {
  phase: 'running',
  rows: [{id: 'TB002WY24Ⅱ-01', status: 'selected'}],
  startMs: epochMs,
  endMs,
});
assert.equal(hasText('未能读取计划状态'), false);
assert.equal(hasText('上次状态'), false);
assert.equal(hasText('计划执行中'), true);
assert.equal(hasText('请核对学校的已选记录。'), false);
ui('read-state', 'click');
failure('state');
assert.equal(hasText('上次状态'), true);
assert.equal(node('course-list').disabled, true);
ui('cancel-plan', 'click');
assert.equal(request('cancelPlan').capability, 'campus.enrollment.submit');
result('cancel', {
  phase: 'cancelled',
  rows: [
    {id: 'TB002WY24Ⅱ-01', status: 'selected'},
    {id: 'TB001WY24Ⅱ-01', status: 'unconfirmed'},
    {id: 'TB001WY24Ⅱ-02', status: 'not-attempted'},
  ],
});
assert.equal(hasText('上次状态'), false);
assert.equal(hasText('计划已取消'), true);
assert.equal(hasText('请核对学校的已选记录。'), true);
assert.deepEqual(view().nodes.find(item => item.type === 'table').rows.map(row => row.cells[1]), [
  '已选中', '结果待核对', '未尝试',
]);
assert.equal(node('course-list').disabled, false);
result('state', {phase: 'completed', rows: [
  {id: 'TB002WY24Ⅱ-01', status: 'same-course'},
  {id: 'TB001WY24Ⅱ-01', status: 'conflict'},
]});
assert.equal(hasText('计划已结束'), true);
assert.equal(hasText('请核对学校的已选记录。'), false);
assert.deepEqual(view().nodes.find(item => item.type === 'table').rows.map(row => row.cells[1]), [
  '已有同课教学班', '时间冲突',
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
