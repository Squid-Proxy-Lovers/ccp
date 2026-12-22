// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {creatorLabel} from '../../crates/server/web/src/views/context/creator.ts';

test('shelf and book bylines use registered identities without guessing from agent labels', () => {
  const id = '5a31cfe3-b9ed-47f3-951d-000000000100';
  const client = {kind: 'client', id, name: 'Indexer', agent: 'Admin Alice'};
  assert.equal(creatorLabel({created_by: client}), 'By Indexer (client)');
  assert.equal(creatorLabel({created_by: {kind: 'admin', id, name: 'Alice'}}), 'By Alice (admin)');
  const generated = {...client, name: 'client-' + id.replaceAll('-', '')};
  assert.equal(creatorLabel({created_by: generated}), 'By client 5a31cfe3');
  assert.equal(creatorLabel({}), 'Creator unknown');
  assert.equal(creatorLabel({created_by: null}), 'Creator unknown');
  assert.equal(creatorLabel({created_by: {...client, name: ' '}}), 'Creator unknown');
});
