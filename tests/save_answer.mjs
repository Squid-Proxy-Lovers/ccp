// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {canSaveAnswer, destinations, draftError, reviewAnswer} from '../crates/server/web/src/manager/saveAnswer.ts';

const workspace_id = crypto.randomUUID();
const shelf = {workspace_id, id: crypto.randomUUID(), name: 'Team'};
const book = {workspace_id, id: crypto.randomUUID(), shelf_id: shelf.id, name: 'Research'};
const receipt = {entry_id: crypto.randomUUID(), revision: 1};

function panel() {
  const scope = {kind: 'workspace', workspace_id, role: 'admin'};
  const session = {manager: 'local', identity: {scope, permissions: ['create_entry']}, csrf_token: 'session-one'};
  const reads = [], writes = [];
  return {
    session, workspace: {id: workspace_id, archived: false}, view: 'overview', generation: 1, pending: null,
    isCurrent() { return this.session === session; }, forSession() { return this; },
    reads, writes,
    async read(path, body) {
      reads.push({path, body});
      return path.endsWith('/books/get') ? book : shelf;
    },
    async request(path, body, confirmed) {
      writes.push({path, body});
      confirmed(receipt);
      return receipt;
    },
  };
}

test('saving requires current workspace authority, a free write slot and no outstanding secrets', () => {
  assert.equal(canSaveAnswer(panel()), true);
  for (const change of [
    app => { app.session.manager = undefined; }, app => { app.view = 'global-guidance'; },
    app => { app.session.identity.scope.kind = 'instance'; }, app => { app.workspace.id = crypto.randomUUID(); },
    app => { app.workspace.archived = true; }, app => { app.session.identity.permissions = []; },
    app => { delete app.session.identity.permissions; }, app => { app.session.identity.permissions = ['create_shelf']; },
    ...['pending', 'locked', 'dirty', 'draft', 'activating', 'createdWorkspace', 'accessSecret', 'accessWrites', 'workspaceCreates']
      .map(key => app => { app[key] = true; }),
  ]) {
    const app = panel();
    change(app);
    assert.equal(canSaveAnswer(app), false);
    assert.equal(reviewAnswer(app, shelf, book, 'Title', 'Answer'), null);
  }
});

test('destination pages carry no draft text and reject mixed workspaces, shelves or duplicate IDs', async () => {
  const app = panel(), after = crypto.randomUUID();
  let items = [book];
  app.read = async (path, body) => {
    assert.equal(path, '/api/v1/content/books/list');
    assert.deepEqual(body, {workspace_id, shelf_id: shelf.id, after, limit: 32});
    return {items, next_cursor: null};
  };
  const page = () => destinations(app, after, 32, shelf.id);
  assert.deepEqual((await page()).items, items);
  for (items of [[book, book], [{...book, workspace_id: crypto.randomUUID()}], [{...book, shelf_id: crypto.randomUUID()}]]) {
    await assert.rejects(page(), /Invalid destination/);
  }
});

test('review validates UTF-8 limits and sends only the reviewed entry once, on confirmation', async () => {
  assert.equal(draftError('é'.repeat(128), 'a'.repeat(256 * 1024)), '');
  for (const title of ['', 'é'.repeat(129), 'a\nb', 'a\u202eb']) assert.ok(draftError(title, 'Answer'));
  assert.ok(draftError('Title', ' '));
  assert.ok(draftError('Title', 'é'.repeat(131073)));
  const app = panel();
  const entry = reviewAnswer(app, shelf, book, '  Edited title  ', 'Edited\nanswer ');
  assert.equal(app.pending, null);
  assert.deepEqual(app.reads, []);
  assert.deepEqual(app.writes, []);
  assert.equal(await entry.retry(), false);
  assert.deepEqual(await Promise.all([entry.confirm(), entry.confirm()]), [true, false]);
  assert.deepEqual(app.reads, [
    {path: '/api/v1/content/books/get', body: {workspace_id, node_id: book.id}},
    {path: '/api/v1/content/shelves/get', body: {workspace_id, node_id: shelf.id}},
  ]);
  const {operation_id} = app.writes[0].body;
  assert.ok(operation_id);
  assert.deepEqual(app.writes, [{path: '/api/v1/content/entries/mutate', body: {
    workspace_id, operation_id, agent: null,
    change: {action: 'create', book_id: book.id, name: 'Edited title', content: {description: '', labels: [], text: 'Edited\nanswer '}},
  }}]);
  assert.equal(app.pending, null);
  assert.equal(await entry.retry(), false);
});

test('a superseded selection, authority or competing draft during confirmation retires the review', async () => {
  for (const change of [
    app => { app.generation++; }, app => { app.session = {...app.session}; },
    app => { app.session.identity.permissions = []; }, app => { app.pending = {body: 'other'}; },
    app => { app.dirty = true; }, app => { app.workspace.archived = true; },
    (_, target) => { target.name = 'Renamed'; }, (_, target) => { target.workspace_id = crypto.randomUUID(); },
  ]) {
    const app = panel();
    const entry = reviewAnswer(app, shelf, book, 'Title', 'Answer');
    app.read = async path => {
      if (path.endsWith('/books/get')) return book;
      const target = {...shelf};
      change(app, target);
      return target;
    };
    assert.equal(await entry.confirm(), false);
    assert.deepEqual(app.writes, []);
    assert.notEqual(app.pending, entry.intent);
  }
});

test('uncertain responses retain the reviewed operation until an explicit exact retry', async () => {
  for (const result of [null, {...receipt, revision: 2}, {...receipt, entry_id: 'invalid'}]) {
    const app = panel(), request = app.request;
    const entry = reviewAnswer(app, shelf, book, 'Title', 'Answer');
    app.request = async (path, body, confirmed) => {
      app.writes.push({path, body});
      if (!result) throw new Error('Lost reply.');
      confirmed(result);
      return result;
    };
    assert.equal(await entry.confirm(), false);
    assert.equal(app.pending, entry.intent);
    assert.equal(await entry.confirm(), false);
    assert.equal(app.writes.length, 1);
    app.request = request;
    assert.equal(await entry.retry(), true);
    assert.equal(app.pending, null);
    assert.deepEqual(app.writes[1], app.writes[0]);
  }
});

test('a verified first-save conflict permits editing but a retry remains uncertain', async () => {
  const app = panel();
  const attempt = reviewAnswer(app, shelf, book, 'Taken', 'Answer');
  const conflict = Object.assign(new Error(), {status:409, code:'content_conflict'});
  app.request = async () => { throw conflict; };
  assert.equal(await attempt.confirm(), 'conflict');
  assert.equal(app.pending, null);
  const lost = reviewAnswer(app, shelf, book, 'New title', 'Answer');
  app.request = async () => { throw new Error('Lost reply'); };
  assert.equal(await lost.confirm(), false);
  app.request = async () => { throw conflict; };
  assert.equal(await lost.retry(), false);
  assert.equal(app.pending, lost.intent);
});
