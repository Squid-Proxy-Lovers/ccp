// SPDX-License-Identifier: AGPL-3.0-or-later
// Run with node --experimental-strip-types --test tests/coordination.test.mjs
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {archiveTime, localTime} from '../src/lib/archiveTime.js';
import {suggest, byteSize} from '../src/views/coordination/model.ts';

test('an omitted schedule stays null, while valid future local times retain seconds', () => {
  assert.equal(archiveTime(''), null);
  const epoch = archiveTime('2032-05-24T14:35:12', 0);
  assert.equal(localTime(epoch), '2032-05-24T14:35:12');
  assert.equal(localTime(archiveTime('2032-05-24T14:35', 0)), '2032-05-24T14:35:00');
  assert.throws(() => archiveTime('2032-05-24T14:35:12', epoch * 1000));
  assert.throws(() => archiveTime('2032-02-31T14:35:12', 0));
  assert.throws(() => archiveTime('not a date', 0));
});

test('text budgets use actual UTF-8 bytes', () => {
  assert.equal(byteSize('👍🏼'), 8);
});

const roster = {agents: [
  {name: 'a', state: 'working', pending: 1},
  {name: 'b', state: 'idle', pending: 0},
  {name: 'c', state: 'offline', pending: 0},
]};
const board = {
  tasks: [{state: 'assigned', assignee: 'a'}, {state: 'completed', assignee: 'b'}],
  capabilities: [
    {agent: 'a', skills: ['Rust'], tools: ['cargo'], repo: 'core', model: 'a'},
    {agent: 'c', skills: ['Rust', 'review'], tools: ['cargo'], repo: 'core', model: 'c'},
  ],
};

test('recommendation matches capabilities, excludes offline peers and reports workload', () => {
  const best = suggest('Review Rust', roster, board);
  assert.equal(best.agent.name, 'a');
  assert.equal(best.open, 1);
  assert.deepEqual(best.matches, ['Rust']);
  assert.equal(suggest('unmatched', roster, board).agent.name, 'b');
  assert.equal(suggest('unmatched', roster, board).open, 0);
});

test('recommendation stays within eligible group membership', () => {
  assert.equal(suggest('Rust', {agents: roster.agents.slice(1)}, board).agent.name, 'b');
  assert.equal(suggest('Rust', {agents: roster.agents.slice(2)}, board), undefined);
});
