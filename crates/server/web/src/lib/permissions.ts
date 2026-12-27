// SPDX-License-Identifier: AGPL-3.0-or-later
// Stored grants and caps. A list containing every action is still a cap.
export type Permissions = string[] | null;

export const permissionGroups = [
  {label: 'Content', actions: [
    ['create_shelf', 'Create shelves'], ['create_book', 'Create books'],
    ['create_entry', 'Create entries'], ['append_entry', 'Append to entries'],
    ['revise_entry', 'Revise entries'],
  ]},
  {label: 'Archives & retention', actions: [
    ['archive_entry', 'Archive entries'], ['restore_entry', 'Restore entries'],
    ['archive_shelf', 'Archive shelves'], ['restore_shelf', 'Restore shelves'],
    ['purge_entry', 'Purge entries'], ['manage_retention', 'Manage retention'],
  ]},
  {label: 'Workspace', actions: [
    ['publish_guidance', 'Publish guidance'], ['clear_status', 'Clear status messages'],
  ]},
  {label: 'Client access', actions: [
    ['invite_read', 'Invite read-only clients'], ['invite_write', 'Invite read/write clients'],
    ['readmit_client', 'Readmit clients'], ['open_enrollment', 'Open enrollment'],
    ['close_enrollment', 'Close enrollment'], ['revoke_invitation', 'Revoke invitations'],
    ['revoke_grant', 'Revoke grants'], ['recover_client', 'Recover clients'],
    ['revoke_recovery', 'Revoke recovery invitations'],
  ]},
] as const;

type Action = typeof permissionGroups[number]['actions'][number];
const actions: Action[] = permissionGroups.flatMap<Action>(group => group.actions);
export const permissionIds = actions.map(([id]) => id);
const labels = new Map<string, string>(actions);
const whileArchived = new Set<Action[0]>([
  'purge_entry', 'close_enrollment', 'revoke_invitation', 'revoke_grant', 'recover_client', 'revoke_recovery',
]);

export const presets: {label: string; ids: Action[0][]}[] = [
  {label: 'Read only', ids: []},
  {label: 'Contributor', ids: ['create_entry', 'append_entry', 'revise_entry']},
  {label: 'Content editor', ids: [...permissionGroups[0].actions.map(([id]) => id),
    'archive_entry', 'restore_entry', 'archive_shelf', 'restore_shelf']},
  {label: 'Client manager', ids: permissionGroups[3].actions.map(([id]) => id)},
  {label: 'All listed actions', ids: permissionIds},
];

export function knownPermissions(value: unknown): value is Permissions {
  return value === null || (Array.isArray(value) && new Set(value).size === value.length && value.every(id => labels.has(id)));
}

export function samePermissions(a: Permissions, b: Permissions): boolean {
  if (a === null || b === null) return a === b;
  return a.length === b.length && a.every(id => b.includes(id));
}

export function permissionLabel(value: Permissions, key: boolean): string {
  if (value === null) return key ? 'Inherit account' : 'Full administrator';
  return presets.find(preset => samePermissions(value, preset.ids))?.label ?? `${value.length} selected`;
}

// Never preselect actions a limited account could only gain in the future.
export function permissionChoices(grant: Permissions, key: boolean) {
  const choices: {label: string; ids: Permissions}[] = [{label: permissionLabel(null, key), ids: null}];
  choices.push(...presets.filter(preset => grant === null || preset.ids.every(id => grant.includes(id))));
  if (grant && !choices.some(choice => samePermissions(choice.ids, grant))) {
    choices.push({label: 'Pin current actions', ids: grant});
  }
  return choices;
}

export function actionNames(ids: string[]): string {
  return permissionIds.filter(id => ids.includes(id)).map(id => labels.get(id)).join(', ');
}

export function describePermissions(value: Permissions, key: boolean): string {
  if (value === null || !value.length || value.length === permissionIds.length) return permissionLabel(value, key);
  const omitted = permissionIds.filter(id => !value.includes(id));
  if (omitted.length < value.length) return `All listed actions except ${actionNames(omitted)}`;
  return actionNames(value);
}

export function accountGrant(admin: {is_owner: boolean; permissions: Permissions}): Permissions {
  return admin.is_owner ? null : admin.permissions;
}

export function effectivePermissions(value: Permissions, account: Permissions, archived: boolean) {
  const selected = permissionIds.filter(id => (value ?? account ?? permissionIds).includes(id));
  const blocked = selected.filter(id => account !== null && !account.includes(id));
  const granted = selected.filter(id => !blocked.includes(id));
  const paused = granted.filter(id => archived && !whileArchived.has(id));
  const effective = granted.filter(id => !paused.includes(id));
  return {selected, blocked, paused, effective};
}

export function ownerAccess(value: Permissions): string {
  return value === null
    ? 'This key has owner access to the team, keys, ownership transfer and workspace lifecycle.'
    : 'This key can’t manage the team, keys, ownership transfer or workspace lifecycle.';
}

export function effectiveDetails(value: Permissions, account: Permissions, archived: boolean) {
  const {effective, blocked, paused} = effectivePermissions(value, account, archived);
  const details = [{label: 'Effective access', value: describePermissions(effective, true)}];
  if (blocked.length) details.push({label: 'Blocked by account', value: describePermissions(blocked, true)});
  if (paused.length) details.push({label: 'Paused while archived', value: describePermissions(paused, true)});
  return details;
}
