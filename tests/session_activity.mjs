// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {reportActivity, verifySession} from '../crates/server/web/src/lib/sessionRequests.js';
import {watchActivity} from '../crates/server/web/src/lib/sessionActivity.js';

function tracker() {
  let now = 1000;
  const timers = new Map(), handlers = new Map(), calls = [];
  const target = {
    hidden:false,
    addEventListener: (type, listener) => handlers.set(type,listener),
    removeEventListener: (type, listener) => { assert.equal(handlers.get(type),listener); handlers.delete(type); },
  };
  const clock = {
    Date:{now:()=>now},
    setTimeout(fn, delay) { timers.set(fn,now+delay); return fn; },
    clearTimeout(fn) { timers.delete(fn); },
  };
  const stop = watchActivity(target,target,async()=>calls.push(now),clock);
  return {
    calls, target, stop,
    fire(type, event={}) { handlers.get(type)?.({isTrusted:true,...event}); },
    async advance(ms) {
      await Promise.resolve();
      now += ms;
      for (const [fn, at] of timers) {
        if (at <= now) { timers.delete(fn); await fn(); }
      }
    },
  };
}

test('only trusted interaction renews a visible panel', async () => {
  const t = tracker();
  for (const type of ['focus','scroll','load','pointermove','visibilitychange']) t.fire(type);
  t.fire('click',{isTrusted:false});
  t.fire('keydown',{repeat:true});
  t.target.hidden = true;
  t.fire('pointerdown');
  t.target.hidden = false;
  await t.advance(86_400_000);
  assert.deepEqual(t.calls,[]);
  for (const type of ['pointerdown','keydown','input','click','wheel']) {
    t.fire(type);
    await t.advance(60_000);
  }
  assert.equal(t.calls.length,5);
  t.stop();
  t.fire('click');
  assert.equal(t.calls.length,5);
});

test('a burst reports the last edit once and never becomes an idle heartbeat', async () => {
  const t = tracker();
  t.fire('click');
  t.fire('pointerdown');
  for (let i=0; i<25; i++) { await t.advance(1000); t.fire('input'); }
  assert.deepEqual(t.calls,[1000]);
  await t.advance(5000);
  assert.deepEqual(t.calls,[1000,31000]);
  await t.advance(86_400_000);
  assert.equal(t.calls.length,2);
});

test('a pending activity report cannot run after suspension, hiding, or sign-out', async () => {
  for (const end of ['suspend','hidden','pagehide','stop']) {
    const t = tracker();
    t.fire('keydown');
    await t.advance(2000);
    t.fire('input');
    if (end === 'hidden') {
      t.target.hidden=true;
      t.fire('visibilitychange');
      t.target.hidden=false;
    }
    if (end === 'pagehide') t.fire('pagehide');
    if (end === 'stop') t.stop();
    await t.advance(end === 'suspend' ? 3600000 : 28000);
    assert.equal(t.calls.length,1,end);
  }
});

function fixture() {
  const session={expires_at:100,idle_timeout_seconds:86400,csrf_token:'session-proof',identity:{key_id:'key',scope:{kind:'instance'}}};
  const state={session, generation:1, locked:false, dirty:true, pending:{body:'draft'}};
  const lock=()=>{ state.locked=true; };
  return {session,state,lock};
}

test('a later session deadline wins without replacing the session or changing a pending write', async () => {
  const {session,state,lock}=fixture();
  const pending=state.pending;
  const earlier=Promise.withResolvers();
  const check=verifySession(state,{lock,wire:()=>earlier.promise});
  await reportActivity(state,{lock,wire:async (path, body, proof) => {
    assert.equal(path,'/api/v1/admin/session/activity');
    assert.equal(body,'{}');
    assert.equal(proof,session.csrf_token);
    return {expires_at:200};
  }},session);
  assert.equal(session.expires_at,200);
  earlier.resolve({...session,expires_at:101});
  await check;
  assert.equal(session.expires_at,200);
  await verifySession(state,{lock,wire:async()=>({...session,expires_at:300})});
  assert.equal(session.expires_at,300);
  assert.equal(state.session,session);
  assert.equal(state.pending,pending);
  assert.equal(state.dirty,true);
  assert.equal(state.generation,1);
  assert.equal(state.locked,false);
});

test('fixed sessions, late replies and transient failures cannot change a different login', async () => {
  const {session,state,lock}=fixture();
  delete session.idle_timeout_seconds;
  let sent = 0;
  await reportActivity(state,{lock,wire:async()=>{sent++;}},session);
  assert.equal(sent,0);
  session.idle_timeout_seconds=86400;
  const late=Promise.withResolvers();
  const work=reportActivity(state,{lock,wire:()=>late.promise},session);
  state.session={...session,csrf_token:'another-proof'};
  late.resolve({expires_at:500});
  await work;
  assert.equal(session.expires_at,100);
  assert.equal(state.session.expires_at,100);
  for (const status of [503,401,403]) {
    state.locked=false;
    await reportActivity(state,{lock,wire:async()=>{throw Object.assign(new Error('Refused'),{status});}},state.session);
    assert.equal(state.locked,status!==503);
  }
});
