// SPDX-License-Identifier: AGPL-3.0-or-later
export interface Scope { kind: 'instance' | 'workspace'; workspace_id?: string; role?: string }
export interface Session {
  discord?: {name: string; avatar: boolean; member: boolean};
  manager?: 'local' | 'connector';
  manager_chat?: boolean;
  manager_chatgpt?: boolean;
  manager_chat_model?: string;
  instance_id: string;
  csrf_token: string;
  expires_at: number;
  idle_timeout_seconds?: number;
  identity: { key_id: string; key_name: string; principal_id: string; principal_name: string; scope: Scope; permissions?: string[]; key_restricted?: boolean };
}
export interface Workspace { id: string; name: string; archived: boolean; [key: string]: unknown }
/** Any frozen intent instance; identity matters, so keep the object rather than copying it. */
export interface PendingWork { readonly kind?: string; readonly body: string }
export type View = 'overview' | 'context' | 'access' | 'reported' | 'guidance' | 'settings' | 'global-guidance' | 'workspaces' | 'updates' | 'server' | 'identity';
export interface Page<T> { items: T[]; next_cursor: string | null }

/** Acknowledged access secret, held only in this identity’s memory until dismissed. */
export interface AccessSecret { kind?: 'enrollment_link'; title: string; value: string; workspace_id: string; workspace_name?: string }

export type UpdateAction = 'check' | 'install' | 'set_mode';
/** Verified server update status (lib/serverUpdates.js). Versions are plain semver without `v`. */
export interface ServerUpdates {
  readonly current: string;
  readonly latest: string | null;
  readonly available: boolean;
  readonly mode: 'manual' | 'automatic' | 'disabled';
  readonly mode_editable?: boolean;
  readonly suspended_mode?: 'manual' | 'automatic';
  readonly mode_sync_pending?: boolean;
  readonly state: 'idle' | 'checking' | 'installing' | 'failed' | 'restart_required';
  readonly error: string | null;
}
