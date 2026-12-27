// SPDX-License-Identifier: AGPL-3.0-or-later
// Writes for clients & access. None of these endpoints has an operation ID, so a
// sent request is never retried: a lost or unverifiable response becomes an
// unconfirmed outcome that keeps the original request, and a confirmed one
// re-checks the session before any one-time secret is shown.
import {
  invitationPage, invitationStatus, recoveryPage, recoveryStatus, enrollmentStatus,
  AdmissionAttempt, EnrollmentAttempt, ClientAccessAttempt, SecurityAttempt, canManageTeam,
} from '../../lib/model.js';
import {LinkAttempt} from '../../lib/link_issuance.js';
import {app as panelApp, type ViewApp} from '../../lib/app.svelte';
import {verifySession} from '../../lib/sessionRequests.js';
import type {Session, Workspace} from '../../lib/types';
import {knownPermissions, type Permissions} from '../../lib/permissions';

export interface Grant {
  id: string; client_id: string; client_name: string; role: string;
  revoked_at: number | null; client_disabled: boolean;
}
export interface GrantPage { grants: Grant[]; next_cursor: string | null }
export interface Admin { id: string; name: string; is_owner: boolean; enabled: boolean; permissions: Permissions }
export interface WorkspaceKey {
  id: string; name: string; principal_id: string; revoked_at: number | null;
  expires_at: number | null; role_active: boolean; permissions: Permissions;
}
export interface InvitationStatus {
  invitation_id: string; uses: number; max_uses: number | null; expires_at: number | null;
  revoked: boolean; expired: boolean; initial_closed: boolean; issuer_authorized: boolean;
  target_client_id: string | null;
}
export interface Invitation { kind: 'initial_group' | 'individual'; role: string; status: InvitationStatus }
export interface Enrollment {
  workspace_id: string; phase: 'unused' | 'open' | 'closed'; closed_at: number | null;
  has_admission_history: boolean; workspace_archived: boolean; can_open: boolean;
  invitation: InvitationStatus | null;
}
export type RecoveryScope = {kind: 'instance'} | {kind: 'workspace'; workspace_id: string};
export interface RecoveryItem {
  invitation_id: string;
  status: {expires_at: number; revoked: boolean; expired: boolean; redeemed: boolean; issuer_authorized: boolean};
}

export interface Attempt {
  kind: string; path: string; body: string; requestBody: string; workspace_id: string;
  request(session: Session): {body: string; proof: string};
}
export interface Observation { note: string; text: string }

/** Labels for one kind of uncertain action, kept close to the original panel's copy. */
export interface Wording {
  pendingTitle: string; pendingBody: string; pendingNotice: string;
  original: string; copyOriginal: string; observe: string;
  forget: string; forgetConfirm: string;
  localTitle: string; localBody: string; localLabel: string; copyLocal: string;
  rereadLocal?: string;
  discardLocal: string; discardConfirm: string;
  discardedTitle: string; discardedBody: string;
  reread: string;
}

export type Outcome =
  | {phase: 'pending'; wording: Wording; attempt: Attempt; error: string; observe: () => Promise<Observation>; observation?: Observation}
  | {phase: 'local'; wording: Wording; attempt: Attempt}
  | {phase: 'done'; title: string; message: string; note?: string; reread: string}
  | {phase: 'discarded'; title: string; body: string; reread: string};
export type Report = (outcome: Outcome) => void;

export const roles = [{value: 'read', label: 'Read only'}, {value: 'read_write', label: 'Read / write'}];
export const roleLabel = (role: string) => role === 'read_write' ? 'Read / write' : 'Read only';
export const scopeLabel = (scope: RecoveryScope, workspace: Workspace) => scope.kind === 'instance'
  ? 'All workspaces on this instance where the client is still authorized'
  : `Only workspace ${workspace.name} (${workspace.id})`;

const READ_ACCESS = 'Back to access';

const shared = {
  original: 'Original request', copyOriginal: 'Copy request',
  pendingNotice: 'Request not confirmed. CCP kept the original request and didn’t retry it.',
  forget: 'Forget locally', forgetConfirm: 'Keep a copy first. The server request may still complete.',
  localTitle: 'Request kept locally', localBody: 'This copy is only in this tab. The server request was not cancelled.',
  localLabel: 'Local request', copyLocal: 'Copy request',
  discardLocal: 'Discard local copy', discardConfirm: 'Discard this copy? The server request may still complete.',
  discardedTitle: 'Local copy discarded', discardedBody: 'Check current access before making another change. The original request may still complete.',
};

export const wording = {
  admission: {
    ...shared, pendingTitle: 'Invitation change not confirmed',
    pendingBody: 'Check invitations first. The list can’t confirm this request or recover a secret.',
    observe: 'Check invitations', reread: READ_ACCESS,
  },
  enrollment: {
    ...shared, pendingTitle: 'Enrollment change not confirmed',
    pendingBody: 'Check the current group. If you lost the link, revoke it or close group enrollment and invite clients individually. The group can’t reopen.',
    observe: 'Check enrollment', reread: READ_ACCESS,
  },
  clientAccess: {
    ...shared, pendingTitle: 'Client access change not confirmed',
    pendingBody: 'Check access and keep a copy of the original request. The history can’t confirm this change or recover a secret.',
    observe: 'Check client access', reread: READ_ACCESS,
  },
  security: {
    ...shared, pendingTitle: 'Team change not confirmed',
    pendingBody: 'Check administrators and keys first. A secret can’t be retrieved. Appointing the same name again could create a second identity.',
    observe: 'Check team access', rereadLocal: 'Discard and reload team', reread: 'Back to team',
  },
} satisfies Record<string, Wording>;

// ---- shared flow ------------------------------------------------------------

interface SendOptions {
  createsSecret: boolean;
  settleDraft: () => void;
  ask?: () => Promise<boolean>;
}

function requireSecretSlot(app: ViewApp, createsSecret: boolean): void {
  if (createsSecret && app.accessSecret) throw new Error('Save and dismiss the previous access secret before issuing another.');
}

/** Sends once after validation and confirmation. Lost responses come back as `error`. */
async function send(app: ViewApp, attempt: Attempt, accept: (result: any) => boolean, refusal: string, {createsSecret, settleDraft, ask}: SendOptions): Promise<{operation: ViewApp; result: any} | {operation: ViewApp; error: Error} | null> {
  requireSecretSlot(app, createsSecret);
  if (ask && !await ask()) return null;
  // The operation owns facts; the component only owns rendering and focus.
  const operation = app.forSession();
  const workspaceName = app.workspace?.id === attempt.workspace_id ? app.workspace.name : undefined;
  panelApp.accessWrites += 1;
  try {
    await verifySession(app, {wire: app.wire, lock: app.lock});
    requireSecretSlot(operation, createsSecret);
    operation.pending = attempt;
    try {
      const request = attempt.request(operation.session as Session);
      const result = await operation.wire(attempt.path, request.body, request.proof);
      if (!accept(result)) throw new Error(refusal);
      operation.pending = null;
      operation.clean();
      if (createsSecret && attempt.path === '/api/v1/admin/invitations/link' && nonEmpty(result.enrollment_link)) operation.accessSecret = {
        kind: 'enrollment_link', title: `Enrollment link (${result.invitation_id})`,
        value: result.enrollment_link, workspace_id: attempt.workspace_id, workspace_name: result.workspace_name,
      };
      else if (createsSecret && nonEmpty(result.secret)) operation.accessSecret = {
        title: result.key_id ? `Workspace admin key (${result.key_id})` : `Client invitation (${result.invitation_id})`,
        value: result.secret, workspace_id: attempt.workspace_id, workspace_name: workspaceName,
      };
      operation.effect(settleDraft);
      return {operation, result};
    } catch (error) {
      operation.effect(settleDraft);
      return {operation, error: error as Error};
    }
  } finally { panelApp.accessWrites -= 1; }
}

function unconfirmed(app: ViewApp, report: Report, words: Wording, attempt: Attempt, error: Error, observe: () => Promise<Observation>): void {
  report({phase: 'pending', wording: words, attempt, error: error.message, observe});
  app.notice(words.pendingNotice, 'warning');
}

/** A confirmed write must still be followed by a valid session before showing more. */
async function stillSignedIn(app: ViewApp, lockMessage: string): Promise<boolean> {
  try { await verifySession(app, {wire: app.wire, lock: app.lock}); return true; }
  catch { app.lock(lockMessage); return false; }
}

const text = (value: unknown) => JSON.stringify(value, null, 2);
const nonEmpty = (value: unknown) => typeof value === 'string' && value !== '';

// ---- invitations --------------------------------------------------------------

const INVITATIONS = '/api/v1/admin/invitations/';

export async function changeAdmission(app: ViewApp, report: Report, workspace: Workspace, action: 'individual' | 'revoke', body: Record<string, unknown>, settleDraft: () => void = () => {}): Promise<void> {
  const attempt = new AdmissionAttempt(app.session, workspace, action, body) as Attempt;
  const sent = await send(app, attempt, result => action === 'individual'
    ? nonEmpty(result?.invitation_id) && nonEmpty(result.secret) : result?.completed === true,
  'The invitation response could not be verified.', {createsSecret: action === 'individual', settleDraft});
  if (!sent) return;
  const operation = sent.operation;
  if ('error' in sent) {
    unconfirmed(operation, report, wording.admission, attempt, sent.error, async () => {
      const original = JSON.parse(attempt.requestBody);
      return original.invitation_id
        ? {note: 'Current status observation; no causal attribution.', text: text(invitationStatus(await operation.read(INVITATIONS + 'status', original), original.invitation_id))}
        : {note: 'First page only; no causal attribution. After investigating and discarding locally, use the full inventory pager.', text: text(invitationPage(await operation.read(INVITATIONS + 'list', {workspace_id: attempt.workspace_id, limit: 16})))};
    });
    return;
  }
  const {result} = sent;
  const confirmed = action === 'individual'
    ? `Invitation creation confirmed: ${result.invitation_id} in workspace ${body.workspace_id}.`
    : `Invitation revocation confirmed: ${body.invitation_id} in workspace ${body.workspace_id}.`;
  if (!await stillSignedIn(operation, confirmed + (action === 'individual'
    ? ' Its one-time secret is retained below because this session could not be checked. Sign in with an authorized workspace key to inspect or revoke this invitation before deliberately issuing another.'
    : ' Sign in with an authorized workspace key to inspect current status; revocation is already confirmed.'))) return;
  report({phase: 'done', title: action === 'individual' ? 'Invitation created' : 'Invitation revoked', message: confirmed, reread: READ_ACCESS});
  operation.notice(action === 'individual' ? 'Copy the invitation privately before leaving.' : 'Invitation revoked. Existing access is unchanged.', 'success');
}

/** Deliberate issuance only: retain an uncertain request without retrying it. */
export async function changeLink(app: ViewApp, report: Report, attempt: LinkAttempt, settleDraft: () => void, ask: () => Promise<boolean> = async () => true): Promise<boolean> {
  const words = attempt.kind === 'enrollment' ? wording.enrollment : wording.admission;
  const sent = await send(app, attempt as Attempt, result => { attempt.receipt(result); return true; }, 'The enrollment link response could not be verified.', {createsSecret: true, settleDraft, ask});
  if (!sent) return false;
  const operation = sent.operation;
  if ('error' in sent) {
    unconfirmed(operation, report, words, attempt as Attempt, sent.error, async () => ({
      note: attempt.kind === 'enrollment'
        ? 'Current initial-window observation only; no causal attribution or cancellation. The private link cannot be retrieved.'
        : 'First page only; no causal attribution. The private link cannot be retrieved. Inspect current state before another issuance.',
      text: text(attempt.kind === 'enrollment' ? await readEnrollment(operation, attempt.workspace_id)
        : invitationPage(await operation.read(INVITATIONS + 'list', {workspace_id: attempt.workspace_id, limit: 16}))),
    }));
    return true;
  }
  const {result} = sent;
  const message = `Enrollment link creation confirmed: ${result.invitation_id} in workspace ${attempt.workspace_id}.`;
  if (!await stillSignedIn(operation, message + ' Its private enrollment link is retained below because this session could not be checked. Sign in with an authorized workspace key to inspect or revoke this invitation before deliberately issuing another. An initial group cannot be reopened.')) return true;
  report({phase: 'done', title: 'Enrollment link created', message,
    note: result.expires_at === null ? 'No expiry. Revoke unused admissions when this link is no longer needed.' : `Expires: ${new Date(result.expires_at * 1000).toLocaleString()}.`, reread: READ_ACCESS});
  operation.notice('Enrollment link created. Copy it privately before leaving.', 'success');
  return true;
}

export const linkFields = (form: FormDraft) => ({mode: form.get('mode') || 'short', date: form.get('date'),
  noExpiry: form.get('noExpiry') === 'yes', longLived: form.get('longLived') === 'yes', capacity: form.get('capacity'),
  https: form.get('https'), mtls: form.get('mtls')});

// ---- initial group enrollment ---------------------------------------------------

const ENROLLMENT = '/api/v1/admin/enrollment/status';

export async function readEnrollment(app: ViewApp, workspaceId: string): Promise<Enrollment> {
  return enrollmentStatus(await app.read(ENROLLMENT, {workspace_id: workspaceId}), workspaceId);
}

/** `ask` runs after the attempt validated, so invalid input never reaches a confirmation. */
export async function changeEnrollment(app: ViewApp, report: Report, state: Enrollment, action: 'initial' | 'close', body: Record<string, unknown>, confirmed: boolean, ask: () => Promise<boolean>, settleDraft: () => void = () => {}): Promise<boolean> {
  const attempt = new EnrollmentAttempt(app.session, state, action, body, confirmed) as Attempt;
  const opening = action === 'initial';
  const sent = await send(app, attempt, result => opening
    ? nonEmpty(result?.invitation_id) && nonEmpty(result.secret) : result?.completed === true,
  'The initial-window response could not be verified.', {createsSecret: opening, settleDraft, ask});
  if (!sent) return false;
  const operation = sent.operation;
  if ('error' in sent) {
    unconfirmed(operation, report, wording.enrollment, attempt, sent.error, async () => ({
      note: 'Current observation only; not causal attribution or cancellation.',
      text: text(await readEnrollment(operation, attempt.workspace_id)),
    }));
    return true;
  }
  const {result} = sent;
  const message = opening
    ? `Initial group creation confirmed: ${result.invitation_id} in workspace ${attempt.workspace_id}.`
    : `Initial enrollment closure confirmed in workspace ${attempt.workspace_id}.`;
  if (!await stillSignedIn(operation, message + (opening
    ? ' Its one-time secret is retained below because the session could not be checked. Inspect or revoke this group invitation, or close the window, then use individual invitations. The group cannot be reopened.'
    : ' Sign in with a valid workspace key to inspect current state.'))) return true;
  report({phase: 'done', title: opening ? 'Enrollment opened' : 'Enrollment closed', message, reread: READ_ACCESS});
  operation.notice(opening ? 'Save the group invitation privately.' : 'Enrollment closed. Existing access and individual invitations are preserved.', 'success');
  return true;
}

// ---- client recovery and readmission ------------------------------------------------

const RECOVERY = '/api/v1/admin/recovery/';

export async function readRecovery(app: ViewApp, clientId: string, scope: RecoveryScope, after: string | null): Promise<{invitations: RecoveryItem[]; next_cursor: string | null}> {
  return recoveryPage(await app.read(RECOVERY + 'list', {client_id: clientId, scope, after, limit: 16}), clientId, scope);
}

/** Targeted readmission is refused while the initial group window is open. */
export async function readmissionWindow(app: ViewApp, workspaceId: string): Promise<Enrollment | null> {
  const window = await readEnrollment(app, workspaceId);
  if (window.phase !== 'open') return window;
  app.notice('Close initial group enrollment before targeted readmission. Use the Enrollment tab to manage that window.', 'warning');
  return null;
}

type ClientChange = {action: 'recover' | 'readmit'; expires_at: number; role?: string} | {action: 'revoke_recovery'; invitation_id: string};

export async function changeClientAccess(app: ViewApp, report: Report, workspace: Workspace, client: Grant, change: ClientChange, ask: () => Promise<boolean>, settleDraft: () => void = () => {}): Promise<boolean> {
  const attempt = new ClientAccessAttempt(app.session, workspace, client, change) as Attempt & {client_id: string; scope: RecoveryScope; action: string};
  const sent = await send(app, attempt, result => attempt.action === 'revoke_recovery'
    ? result?.completed === true : nonEmpty(result?.invitation_id) && nonEmpty(result.secret),
  'The client access response could not be verified.', {createsSecret: attempt.action !== 'revoke_recovery', settleDraft, ask});
  if (!sent) return false;
  const operation = sent.operation;
  if ('error' in sent) {
    unconfirmed(operation, report, wording.clientAccess, attempt, sent.error, async () => {
      const original = JSON.parse(attempt.requestBody);
      const value = attempt.action === 'readmit'
        ? invitationPage(await operation.read(INVITATIONS + 'list', {workspace_id: attempt.workspace_id, limit: 16}))
        : attempt.action === 'revoke_recovery'
          ? recoveryStatus(await operation.read(RECOVERY + 'status', original), attempt.client_id, attempt.scope)
          : recoveryPage(await operation.read(RECOVERY + 'list', {client_id: attempt.client_id, scope: attempt.scope, limit: 16}), attempt.client_id, attempt.scope);
      return {note: 'Observation only, not attribution or cancellation. Lists are first pages only; use the full pager after local discard.', text: text(value)};
    });
    return true;
  }
  const {result} = sent;
  const id = result.invitation_id || JSON.parse(attempt.requestBody).invitation_id;
  const what = attempt.action === 'readmit' ? 'Readmission invitation creation'
    : attempt.action === 'recover' ? 'Recovery invitation creation' : 'Recovery invitation revocation';
  const confirmed = `${what} confirmed: ${id} for client ${attempt.client_id}. Scope: ${scopeLabel(attempt.scope, workspace)}.`;
  if (!await stillSignedIn(operation, confirmed + (attempt.action === 'readmit'
    ? ' Its one-time secret is retained below; inspect or revoke this targeted invitation in the workspace inventory before deliberately issuing another.'
    : attempt.action === 'recover'
      ? ' Its one-time secret is retained below; inspect this exact client and scope recovery history and revoke the undelivered invitation before deliberately issuing another.'
      : ' Current metadata can be read after signing in again; existing recovered access was not revoked.'))) return true;
  report({phase: 'done', title: attempt.action === 'recover' ? 'Recovery invitation created' : attempt.action === 'readmit' ? 'Readmission invitation created' : 'Recovery invitation revoked', message: confirmed, reread: wording.clientAccess.reread});
  operation.notice(result.secret ? 'Save the invitation privately.' : 'Invitation revoked. Existing credentials and grants are unchanged.', 'success');
  return true;
}

// ---- administrators and keys ------------------------------------------------------

export type SecurityAction = 'team/appoint' | 'team/revoke' | 'keys/issue' | 'keys/revoke';
type PermissionAction = 'team/permissions' | 'keys/permissions';
const SECURITY_DONE: Record<SecurityAction | PermissionAction, string> = {
  'team/appoint': 'Administrator appointed', 'team/revoke': 'Administrator removed', 'keys/issue': 'Admin key issued', 'keys/revoke': 'Admin key revoked',
  'team/permissions': 'Administrator permissions updated', 'keys/permissions': 'Key permissions updated',
};

export function keyExpired(key: WorkspaceKey, now = Date.now()): boolean {
  return key.expires_at !== null && key.expires_at * 1000 <= now;
}

export async function changePermissions(app: ViewApp, report: Report, admin: Admin, key: WorkspaceKey | undefined,
  permissions: Permissions, ask: () => Promise<boolean>): Promise<void> {
  const session = app.session, workspace = app.workspace;
  if (!session || !workspace || !canManageTeam(session, workspace)) throw new Error('Use this workspace’s unrestricted owner key.');
  if (!app.mayLeave()) return;
  if (!knownPermissions((key ?? admin).permissions) || !knownPermissions(permissions)) {
    throw new Error('Refresh the team to verify permissions before editing.');
  }
  if (key) {
    if (key.principal_id !== admin.id || key.id === session.identity.key_id || key.revoked_at !== null || !admin.enabled || !key.role_active || keyExpired(key)) {
      throw new Error('Choose another active key. Your current login key must stay unrestricted.');
    }
  } else if (admin.is_owner || admin.id === session.identity.principal_id) {
    throw new Error('The owner account always has full access.');
  }

  const action = key ? 'keys/permissions' : 'team/permissions';
  const body = {workspace_id: workspace.id, ...(key ? {key_id: key.id} : {principal_id: admin.id}),
    permissions, expected_permissions: (key ?? admin).permissions};
  const attempt = new SecurityAttempt(session, action, body) as Attempt;
  if (!await ask() || !app.mayLeave()) return;
  if (key && keyExpired(key)) throw new Error('This key has expired.');
  await submitSecurity(app, report, attempt, action, body, () => {});
}

export async function changeSecurity(app: ViewApp, report: Report, action: SecurityAction, body: Record<string, any>, settleDraft: () => void = () => {}, ask?: () => Promise<boolean>): Promise<void> {
  const attempt = new SecurityAttempt(app.session, action, body) as Attempt;
  await submitSecurity(app, report, attempt, action, body, settleDraft, ask);
}

async function submitSecurity(app: ViewApp, report: Report, attempt: Attempt, action: SecurityAction | PermissionAction,
  body: Record<string, any>, settleDraft: () => void, ask?: () => Promise<boolean>): Promise<void> {
  const issuing = action === 'team/appoint' || action === 'keys/issue';
  const editing = action === 'team/permissions' || action === 'keys/permissions';
  const refusal = issuing ? 'The key creation response could not be verified.'
    : editing ? 'The permission change could not be verified.' : 'The revocation response could not be verified.';
  const sent = await send(app, attempt, result => issuing
    ? typeof result?.key_id === 'string' && typeof result.principal_id === 'string' && nonEmpty(result.secret)
      && !(action === 'keys/issue' && result.principal_id !== body.principal_id)
      && !(action === 'team/appoint' && body.principal.kind === 'existing' && result.principal_id !== body.principal.principal_id)
    : result?.completed === true,
  refusal, {createsSecret: issuing, settleDraft, ask});
  if (!sent) return;
  const operation = sent.operation;
  if ('error' in sent) {
    if (editing && 'status' in sent.error && sent.error.status === 409 &&
      'code' in sent.error && sent.error.code === 'content_conflict') {
      operation.pending = null;
      report({phase: 'discarded', title: 'Permissions changed elsewhere',
        body: 'Your changes weren’t saved. Review the latest permissions before editing again.',
        reread: 'Reload team'});
      return;
    }
    const words = editing ? {...wording.security, pendingTitle: 'Permission change not confirmed',
      pendingBody: 'Compare the current permissions with the original request before making another change.'} : wording.security;
    unconfirmed(operation, report, words, attempt, sent.error, async () => {
      const admins = await operation.read('/api/v1/admin/team/list', {workspace_id: attempt.workspace_id, limit: 16});
      const keys = await operation.read('/api/v1/admin/keys/list', {workspace_id: attempt.workspace_id, limit: 16});
      return {note: 'Observed first pages only; this does not confirm this request’s outcome. Use the full paginated view after forgetting locally.', text: text({admins, keys})};
    });
    return;
  }
  const {result} = sent;
  const confirmed = `${SECURITY_DONE[action]}. ` + (result.key_id
    ? `Principal ${result.principal_id}; new key ${result.key_id}. ` : `Target ${body.key_id || body.principal_id}. `);
  if (action === 'keys/revoke' && body.key_id === operation.session?.identity.key_id) {
    operation.lock(confirmed + 'Your current login key was revoked. Sign in using another owner key, or ask the host operator for local owner-key recovery.');
    return;
  }
  if (!await stillSignedIn(operation, confirmed + (result.key_id
    ? 'Its one-time secret is retained below because the session could not be checked. Sign in using a valid workspace owner key, inspect keys, issue a replacement for this principal and revoke the undelivered key. Do not repeat appointment by name.'
    : 'Read current metadata after signing in with a valid owner key.'))) return;
  report({phase: 'done', title: SECURITY_DONE[action], message: confirmed.trim(), reread: wording.security.reread,
    note: editing ? 'Return to the team to see current permissions.' : 'Refresh the team to see current access. Keys are shown only once.'});
  operation.notice(result.key_id ? 'Save the new key privately before leaving.' : SECURITY_DONE[action] + '.', 'success');
}


// ---- form drafts ------------------------------------------------------------------

/**
 * Creation-form fields backed by `app.formDraft`, so typed values survive
 * navigation. Values equal to their default are not stored, which keeps an
 * untouched form from counting as unsaved work.
 */
export class FormDraft {
  // Drafts survive form replacement. A submitted model may finish its cleanup
  // after the outcome replaces the form, but never in a replacement session.
  #app = panelApp.forSession();
  constructor(readonly key: string, readonly defaults: Record<string, string> = {}) {}
  get(name: string): string { return this.#app.drafts[this.key]?.[name] ?? this.defaults[name] ?? ''; }
  set(name: string, value: unknown): void {
    const next = value === null || value === undefined ? '' : String(value);
    if (next === (this.defaults[name] ?? '')) {
      const fields = this.#app.drafts[this.key];
      if (fields) delete fields[name];
    } else this.#app.formDraft(this.key)[name] = next;
  }
  get touched(): boolean { return Object.keys(this.#app.drafts[this.key] ?? {}).length > 0; }
  drop(): void { this.#app.dropFormDraft(this.key); }
}
