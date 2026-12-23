// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {canChangeLifecycle, canDeleteWorkspace, canManageTeam, canPublish, hasPermission, SecurityAttempt,
  ContentAdminIntent, AdmissionAttempt, StatusClearIntent} from '../../crates/server/web/src/lib/model.js';
import {LinkAttempt} from '../../crates/server/web/src/lib/link_issuance.js';
import {verifySession} from '../../crates/server/web/src/lib/sessionRequests.js';
import {effectivePermissions, knownPermissions, permissionChoices, permissionIds, permissionLabel, samePermissions}
  from '../../crates/server/web/src/lib/permissions.ts';

const workspace = {id: 'alpha', archived: false};
const scope = {kind: 'workspace', workspace_id: workspace.id, role: 'owner'};
const session = (permissions, key_restricted = true) => ({
  instance_id: 'instance', csrf_token: 'csrf',
  identity: {scope, key_id: 'key', principal_id: 'admin', permissions, key_restricted},
});

test('inheriting and explicitly capped keys remain distinct even when all actions are selected', () => {
  assert.equal(permissionIds.length, 22);
  assert.equal(knownPermissions(permissionIds), true);
  assert.equal(knownPermissions(['create_entry', 'create_entry']), false);
  assert.equal(knownPermissions(['transfer_owner']), false);
  assert.equal(samePermissions(null, permissionIds), false);
  assert.equal(samePermissions(['create_entry', 'revise_entry'], ['revise_entry', 'create_entry']), true);
  assert.equal(permissionLabel([], false), 'Read only');
  const capped = session(permissionIds);
  assert.equal(canManageTeam(capped, workspace), false);
  assert.equal(canChangeLifecycle(capped, workspace), false);
  assert.equal(canDeleteWorkspace(capped, {...workspace, archived: true}), false);
  assert.equal(canPublish(capped, scope, workspace), true);
  assert.throws(() => new SecurityAttempt(capped, 'keys/permissions', {workspace_id: workspace.id}));
  for (const path of ['team/permissions', 'keys/permissions']) {
    const owner = session(permissionIds, false);
    const body = {workspace_id:workspace.id, permissions:[], expected_permissions:null};
    const change = new SecurityAttempt(owner, path, body);
    assert.deepEqual(JSON.parse(change.request(owner).body), body);
    assert.throws(() => change.request(owner), /retry/);
  }
});

test('key actions reflect the account, restricted keys, paused actions and workspace boundaries', () => {
  const account = ['append_entry', 'invite_read', 'revoke_grant'];
  assert.deepEqual(effectivePermissions(null, account, false).effective, account);
  const choices = permissionChoices(account, true);
  assert.deepEqual(choices.map(option => option.ids), [null, [], account]);
  assert.deepEqual(permissionChoices([], true).map(option => option.ids), [null, []]);
  const cap = ['append_entry', 'revoke_grant', 'invite_write'];
  const archived = effectivePermissions(cap, account, true);
  assert.deepEqual(archived.effective, ['revoke_grant']);
  assert.deepEqual(archived.paused, ['append_entry']);
  assert.deepEqual(archived.blocked, ['invite_write']);
  const s = session(account);
  assert.equal(hasPermission(s, workspace, 'append_entry'), true);
  assert.equal(hasPermission(s, {id: 'other'}, 'append_entry'), false);
  assert.equal(hasPermission(session(undefined), workspace, 'append_entry'), false);
  assert.equal(hasPermission(null, workspace, 'append_entry'), false);
  assert.equal(canPublish(s, scope, workspace), false);
  assert.throws(() => new StatusClearIntent(s, workspace, {}));
  assert.throws(() => new ContentAdminIntent(s, workspace, {archived:true}, 'purge'), /archive action/);
  assert.doesNotThrow(() => new LinkAttempt(s, workspace, 'read', {}));
  assert.throws(() => new LinkAttempt(s, workspace, 'read_write', {}));
  assert.throws(() => new AdmissionAttempt(s, workspace, 'revoke', {workspace_id:'alpha',invitation_id:'id'}));
});

test('a session refresh updates capabilities in place without borrowing a different identity', async () => {
  const original = session(permissionIds, false);
  const state = {session: original, generation: 1};
  let locked = false;
  const verify = current => verifySession(state, {wire: async () => current, lock: () => {locked = true;}});
  await verify(session([]));
  assert.equal(state.session, original);
  assert.equal(canManageTeam(original, workspace), false);
  assert.equal(hasPermission(original, workspace, 'create_shelf'), false);
  assert.equal(locked, false);
  await assert.rejects(verify({...session(permissionIds, false), csrf_token: 'replacement'}));
  assert.equal(locked, true);
  assert.deepEqual(original.identity.permissions, []);
});

import {StructureIntent, structurePolicy} from '../../crates/server/web/src/views/settings/structure.ts';

test('structure settings preserve the other switch and bind retries to the exact session and revision', () => {
  const owner = session(permissionIds, false);
  const current = {workspace_id: workspace.id, revision: 3, clients_create_shelves: true, clients_create_books: false};
  assert.throws(() => structurePolicy({...current, revision: 0}, workspace.id));
  assert.throws(() => structurePolicy({...current, clients_create_books: null}, workspace.id));
  assert.throws(() => structurePolicy(current, 'elsewhere'));
  for (const target of ['shelves', 'books']) {
    const intent = new StructureIntent(owner, current, target);
    const request = intent.request(owner);
    assert.deepEqual(intent.request(owner), request);
    assert.throws(() => intent.request({...owner, csrf_token: 'changed'}));
    const {operation_id, expected_revision, ...payload} = JSON.parse(request.body);
    assert.equal(expected_revision, 3);
    assert.equal(payload.clients_create_shelves, target === 'books');
    assert.equal(payload.clients_create_books, target === 'books');
    const policy = {...payload, revision: 4};
    assert.deepEqual(intent.receipt({operation_id, policy}), policy);
    assert.throws(() => intent.receipt({operation_id: 'other', policy}));
    assert.throws(() => intent.receipt({operation_id, policy: {...policy, revision: 5}}));
    assert.throws(() => intent.receipt({operation_id, policy: {...policy, clients_create_books: !policy.clients_create_books}}));
  }
});
