// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {chatArchive, chatTitle, snapshotTurn} from '../crates/server/web/src/manager/chatHistory.ts';

const workspace = crypto.randomUUID();
const id = crypto.randomUUID();
const chat = {id, updated_at: 123, title:'A recent chat', revision:3, count:2};

test('chat snapshots contain the displayed result without private or executable fields', () => {
  assert.deepEqual(snapshotTurn({role:'assistant',summary:{
    title:'Open invitations', details:'1 open', invitations:[{kind:'Individual', access:'Read only', suffix:'private'}],
    next:'private', proof:'private',
  }}), {role:'result', content:'Open invitations\n1 open\nIndividual (Read only)'});
  assert.deepEqual(snapshotTurn({role:'user',topics:['open'],action:'Check invitations',provider:'ChatGPT',nonce:'secret'}),
    {role:'action',content:'Check invitations'});
  assert.deepEqual(snapshotTurn({role:'assistant',applied:{name:'code-review',variables:{scope:'private'}}}),
    {role:'result',content:'Code review template applied'});
  const title = chatTitle('🌊'.repeat(250));
  assert(Buffer.byteLength(title) <= 160);
  assert(!title.includes('�'));
});

test('chat history queues messages in order across fast replies and new conversations', async () => {
  const held = Promise.withResolvers();
  const calls = [];
  const app = {
    async request(path, body) {
      assert.equal(path, '/api/v1/admin/manager/history');
      calls.push(body);
      if (calls.length === 1) await held.promise;
      const revision = body.expected_revision + 1;
      return {id:body.id, title:'Chat', updated_at:123, revision, count:revision};
    },
    async read(path, body) {
      assert.equal(body.operation, 'list');
      assert.equal(body.workspace_id, workspace);
      assert.equal(calls.length,3);
      return {chats:[]};
    },
  };
  const store = chatArchive(app, workspace, () => true);
  const writer = store.writer(null, assert.fail);
  writer.record({role:'user', content:'First question'});
  writer.record({role:'assistant', content:'First answer'});
  const next = store.writer(null, assert.fail);
  next.record({role:'user', content:'Second question'});
  await Promise.resolve();
  assert.equal(calls.length,1);
  held.resolve();
  await store.list('');
  assert.notEqual(next.id,writer.id);
  assert.equal(writer.revision,2);
  assert.deepEqual(calls.map(c => [c.id,c.expected_revision,c.title]),
    [[writer.id,0,'First question'], [writer.id,1,undefined], [next.id,0,'Second question']]);
});

test('restoring a thread recovers only local model pairs for future local context', async () => {
  const messages = [
    {role:'user', content:'Request'}, {role:'planner',content:'Provider answer'},
    {role:'local_user',content:'Hello'}, {role:'local_assistant',content:'Hi there'},
    {role:'action',content:'Open invitations'}, {role:'result',content:'Result snapshot'},
  ];
  let current = true;
  const app = {async read(){return {...chat, messages, count:messages.length};}};
  const store = chatArchive(app, workspace, () => current);
  const saved = await store.get(id);
  assert.deepEqual(saved.context,[{role:'user',content:'Hello'}, {role:'assistant',content:'Hi there'}]);
  assert.equal(saved.turns[1].specialist,'planner');
  assert.equal(saved.turns.at(-1).snapshot,'Result snapshot');
  app.read = async () => ({...chat, messages:[{role:'user',content:'hello'}, {role:'bad',content:'hidden'}]});
  await assert.rejects(store.get(id),/Unknown message/);
  app.read = async () => { current = false; return {...chat, messages}; };
  await assert.rejects(store.get(id), /account or workspace/);
});

test('a cross-tab conflict halts the old revision and never overwrites a different conversation', async () => {
  let calls = 0;
  const app = {
    async request(_,body) {
      calls++;
      assert.equal(body.expected_revision,3);
      assert.equal(body.id,id);
      throw Object.assign(new Error(), {status:409});
    },
    async read() { return {chats:[chat]}; },
  };
  const issues = [];
  const store = chatArchive(app, workspace, () => true);
  const writer = store.writer(chat, message=>issues.push(message));
  writer.record({role:'user',content:'Question'});
  writer.record({role:'assistant',content:'Reply'});
  await store.list('');
  assert.equal(calls,1);
  assert.equal(issues.length,1);
  assert.match(issues[0],/another tab/);
});

test('clearing local context survives reopening without removing visible messages', async () => {
  const messages = [
    {role:'local_user',content:'Old prompt'}, {role:'local_assistant',content:'Old reply'},
    {role:'result',content:'Local context cleared.'},
    {role:'user',content:'Private context'}, {role:'assistant',content:'Answer'},
    {role:'local_user',content:'New prompt'}, {role:'local_assistant',content:'New reply'},
  ];
  const app = {async read(){return {...chat, messages, count:messages.length};}};
  const saved = await chatArchive(app, workspace, () => true).get(id);
  assert.equal(saved.turns.length,7);
  assert.deepEqual(saved.context.map(turn=>turn.content), ['New prompt','New reply']);
});
