// SPDX-License-Identifier: AGPL-3.0-or-later
import {isStrictUuid} from '../../lib/model.js';

export interface Creator {
  kind: 'client' | 'admin';
  id: string;
  name: string;
  agent?: string | null;
}

// Agent labels are self-reported and cannot establish who created a node.
export function creatorLabel({created_by: creator}: {created_by?: Creator | null}): string {
  if (!creator || !isStrictUuid(creator.id) || (creator.kind !== 'client' && creator.kind !== 'admin')
    || typeof creator.name !== 'string' || !creator.name.trim()) return 'Creator unknown';
  const name = creator.name.trim();
  return creator.kind === 'client' && name === 'client-' + creator.id.replaceAll('-', '')
    ? 'By client ' + creator.id.slice(0, 8)
    : `By ${name} (${creator.kind})`;
}
