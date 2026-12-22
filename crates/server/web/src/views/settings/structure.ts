// SPDX-License-Identifier: AGPL-3.0-or-later
import {signature} from '../../lib/model.js';
import type {Session} from '../../lib/types';

export const STRUCTURE = '/api/v1/admin/content/structure-policy/';
export type StructureTarget = 'shelves' | 'books';

export interface StructurePolicy {
  workspace_id: string;
  revision: number;
  clients_create_shelves: boolean;
  clients_create_books: boolean;
}

export function structurePolicy(value: StructurePolicy, id: string): StructurePolicy {
  if (value?.workspace_id !== id || !Number.isSafeInteger(value.revision) || value.revision < 0
    || typeof value.clients_create_shelves !== 'boolean' || typeof value.clients_create_books !== 'boolean'
    || (value.revision === 0 && (!value.clients_create_shelves || !value.clients_create_books))) {
    throw new Error('The client creation settings could not be verified.');
  }
  return value;
}

export class StructureIntent {
  readonly kind = 'structure';
  readonly workspace_id: string;
  readonly body: string;
  readonly session: string;

  constructor(session: Session, policy: StructurePolicy, target: StructureTarget) {
    structurePolicy(policy, policy.workspace_id);
    if (policy.revision >= Number.MAX_SAFE_INTEGER) throw new Error('The next revision exceeds the browser’s exact numeric range.');
    this.session = signature(session);
    this.workspace_id = policy.workspace_id;
    this.body = JSON.stringify({
      workspace_id: this.workspace_id, operation_id: crypto.randomUUID(), expected_revision: policy.revision,
      clients_create_shelves: target === 'shelves' ? !policy.clients_create_shelves : policy.clients_create_shelves,
      clients_create_books: target === 'books' ? !policy.clients_create_books : policy.clients_create_books,
    });
    Object.freeze(this);
  }

  request(session: Session) {
    if (signature(session) !== this.session) throw new Error('The session changed. This request cannot be retried.');
    return {body: this.body, proof: session.csrf_token};
  }

  receipt(value: {operation_id: string; policy: StructurePolicy}): StructurePolicy {
    const request = JSON.parse(this.body);
    const saved = structurePolicy(value?.policy, this.workspace_id);
    if (value.operation_id !== request.operation_id || saved.revision !== request.expected_revision + 1
      || saved.clients_create_shelves !== request.clients_create_shelves || saved.clients_create_books !== request.clients_create_books) {
      throw new Error('The client creation change could not be verified. Keep the original request.');
    }
    return saved;
  }
}
