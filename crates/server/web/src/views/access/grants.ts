// SPDX-License-Identifier: AGPL-3.0-or-later
import type {Grant} from './actions';

// One client can have multiple grants. Retain each grant and its server order.
export function filterGrants(grants: Grant[], search: string, status: string): Grant[] {
  const query = search.trim().toLowerCase();
  return grants.filter(grant => {
    if (query && ![grant.client_name, grant.client_id, grant.id].some(field => field.toLowerCase().includes(query))) return false;
    switch (status) {
      case 'granted': return grant.revoked_at === null && !grant.client_disabled;
      case 'revoked': return grant.revoked_at !== null;
      case 'disabled': return grant.client_disabled;
      default: return true;
    }
  });
}
