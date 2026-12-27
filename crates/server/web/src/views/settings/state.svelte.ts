// SPDX-License-Identifier: AGPL-3.0-or-later
import {mountedView} from '../../lib/viewLifecycle.js';
// Per-visit state for workspace settings. Writes follow the original panel:
// lifecycle and ownership transfer have no operation ID and are never resent;
// policy changes carry an operation ID and the loaded base revision. After
// any acknowledged or unconfirmed write the cards freeze until a fresh read.
import {ReadTask} from '../../lib/readTask.js';
import {app as panelApp} from '../../lib/app.svelte';
import {LifecycleAttempt, RetentionIntent, TransferAttempt, WorkspaceDeletionIntent, canChangeLifecycle, canDeleteWorkspace,
  canManageTeam, canTransferOwnership, deletionPreview, hasPermission, retentionPolicy, retentionSeconds, workspaceSnapshot} from '../../lib/model.js';
import type {Session, Workspace} from '../../lib/types';
import type {WorkspaceKey} from '../access/actions';
import {STRUCTURE, StructureIntent, structurePolicy, type StructurePolicy, type StructureTarget} from './structure';
import {DELETION, startDeletion, tracked} from './deletion';

const RETENTION_GET = '/api/v1/admin/content/retention/get';
const RETENTION_CHANGE = '/api/v1/admin/content/retention/change';
const INSPECT = '/api/v1/admin/workspaces/inspect';
const ROSTER_PAGE = 32;

export interface Policy { workspace_id: string; revision: number; retention_seconds: number | null; changed_at: number | null }
export interface Admin { id: string; name: string; enabled: boolean; is_owner: boolean }
export interface Preview { workspace_id: string; name: string; lifecycle_revision: number }
export type Attempt = LifecycleAttempt | RetentionIntent | StructureIntent | TransferAttempt;
/** `pending`: outcome unknown. `forgotten`: local tracking dropped, copy kept. `discarded`: copy dropped too. */
export interface Uncertain { attempt: Attempt; error: string; observation: string; stage: 'pending' | 'forgotten' | 'discarded' }

const message = (error: unknown): string => (error as Error).message;
/** Model attempts are plain frozen objects; `app.pending` holds them by identity. */
/** A retention window in the largest whole unit: "30 days", "12 hours", "90 seconds". */
export function duration(seconds: number): string {
  const units: [string, number][] = [['day', 86400], ['hour', 3600], ['minute', 60]];
  const [unit, size] = units.find(([, size]) => seconds % size === 0) ?? ['second', 1];
  const count = seconds / size;
  return `${count.toLocaleString()} ${unit}${count === 1 ? '' : 's'}`;
}
export const describePolicy = (seconds: number | null): string => seconds === null ? 'Manual retention' : duration(seconds);

// An explicit list, even one containing every action, still caps a key.
export function transferKeyReady(key: WorkspaceKey, principalId: string, now = Date.now()): boolean {
  return key.principal_id === principalId && key.role_active === true && key.permissions === null
    && key.revoked_at === null && (key.expires_at === null
      || Number.isSafeInteger(key.expires_at) && key.expires_at * 1000 > now);
}

export class SettingsState {
  #app = mountedView(panelApp);
  #policyRead = new ReadTask(this.#app);
  #structureRead = new ReadTask(this.#app);
  structure = $state.raw<StructurePolicy | null>(null);
  structureError = $state(false);
  #transferRead = new ReadTask(this.#app);
  #rosterRead = new ReadTask(this.#app);
  policy = $state.raw<Policy | null>(null);
  policyError = $state('');
  loading = $state(true);
  /** Set after an acknowledged or unconfirmed write; cleared by a fresh read. */
  frozen = $state(false);
  uncertain = $state.raw<Uncertain | null>(null);
  lifecycleAck = $state('');
  lifecycleNote = $state('');
  retentionReceipt = $state('');
  retention = $state({duration: '' as string | number, unit: '86400', confirmed: false});

  roster = $state.raw<Admin[]>([]);
  rosterNext = $state<string | null>(null);
  rosterAfter = $state<string | null>(null);
  rosterError = $state('');
  rosterLoading = $state(false);
  admin = $state.raw<Admin | null>(null);
  transferKey = $state<'checking' | 'ready' | 'missing' | 'error'>('checking');
  transfer = $state({delivered: false, target: ''});

  preview = $state.raw<Preview | null>(null);
  deletion = $state({typed: '', confirmed: false});

  get session(): Session { return this.#app.session as Session; }
  get workspace(): Workspace { return this.#app.workspace as Workspace; }
  get ownerTools(): boolean { return Boolean(this.#app.session && canManageTeam(this.#app.session, this.#app.workspace)); }
  get canManageRetention(): boolean { return this.#app.writable() && hasPermission(this.session, this.workspace, 'manage_retention'); }

  async init(): Promise<void> {
    await Promise.all([this.loadPolicy(), this.loadRoster(null), this.ownerTools && this.loadStructure()]);
  }

  // ---- reads ---------------------------------------------------------------
  async loadPolicy(replacingDraft = false): Promise<Policy | null> {
    const workspace = this.#app.workspace;
    if (!workspace) return null;
    const policy = await this.#policyRead.run(async readApp => retentionPolicy(await readApp.read(RETENTION_GET, {workspace_id: workspace.id}), workspace.id) as Policy, {
      start: () => { this.loading = true; },
      receive: value => { if (replacingDraft || !this.#app.dirty) this.policy = value; this.policyError = ''; },
      error: error => {
        if (!this.#app.locked) { if (replacingDraft || !this.#app.dirty) this.policy = null; this.policyError = message(error); this.#app.notice('Retention policy unavailable. ' + message(error), 'warning'); }
      },
      finish: () => { this.loading = false; },
    });
    return policy ?? null;
  }

  async loadStructure(): Promise<void> {
    if (!this.#app.writable() || !this.ownerTools) { this.structure = null; return; }
    const id = this.workspace.id;
    await this.#structureRead.run(async app => structurePolicy(await app.read(STRUCTURE + 'get', {workspace_id: id}), id), {
      receive: value => { this.structure = value; this.structureError = false; },
      error: () => { this.structure = null; this.structureError = true; },
    });
  }

  async loadRoster(after: string | null): Promise<void> {
    if (!this.ownerTools || this.workspace.archived) { this.roster = []; return; }
    await this.#rosterRead.run(async readApp => {
      const page = await readApp.read<{admins: Admin[]; next_cursor: string | null}>('/api/v1/admin/team/list',
        {workspace_id: this.workspace.id, after, limit: ROSTER_PAGE});
      if (!Array.isArray(page.admins)) throw new Error('The administrator page could not be verified.');
      return page;
    }, {
      start: () => { this.rosterLoading = true; },
      receive: page => { this.roster = page.admins; this.rosterNext = page.next_cursor; this.rosterAfter = after; this.rosterError = ''; },
      error: error => { if (!this.#app.locked) this.rosterError = message(error); },
      finish: () => { this.rosterLoading = false; },
    });
  }

  /** Header reload preserves selections and unfinished local form state. */
  async reloadMounted(): Promise<void> {
    const [policy] = await Promise.all([this.loadPolicy(), this.loadRoster(this.rosterAfter), this.ownerTools && this.loadStructure()]);
    if (policy && !this.#app.dirty && !this.#app.pending) {
      this.frozen = false;
      this.lifecycleAck = '';
      if (this.uncertain?.stage === 'discarded') this.uncertain = null;
    }
    if (this.admin && !this.#app.dirty && !this.#app.pending && !this.uncertain) {
      const selected = this.roster.find(item => item.id === this.admin?.id);
      if (selected && !this.rosterError && canTransferOwnership(this.session, this.workspace, selected)) {
        this.admin = selected;
        await this.checkTransferKey();
      } else {
        this.admin = null;
        this.transfer = {delivered: false, target: ''};
        this.#app.notice('The recipient could not be verified. Choose an eligible administrator before transferring ownership.', 'warning');
      }
    }
  }

  #resetLocal(): void {
    this.frozen = false;
    this.uncertain = null;
    this.lifecycleAck = '';
    this.lifecycleNote = '';
    this.retentionReceipt = '';
    this.retention = {duration: '', unit: '86400', confirmed: false};
    this.admin = null;
    this.transfer = {delivered: false, target: ''};
    this.preview = null;
    this.deletion = {typed: '', confirmed: false};
  }

  /** Re-reads workspace metadata, the policy and the roster; returns the policy or null. */
  async refresh(): Promise<Policy | null> {
    await this.#app.inspectWorkspace();
    this.#resetLocal();
    const [policy] = await Promise.all([this.loadPolicy(), this.loadRoster(null), this.ownerTools && this.loadStructure()]);
    return policy;
  }

  async reload(lifecycleOnly = false): Promise<void> {
    if (this.#app.pending) { this.#app.notice('Resolve or explicitly forget the original request before reloading.', 'warning'); return; }
    if (this.#app.dirty && !await this.#app.confirmAction({title: 'Discard local draft?',
      body: 'Discard this local configuration draft and read current settings? Copy any text you want to keep first.',
      confirm: 'Discard and reload', destructive: true})) return;
    // Keep the draft recoverable until the replacement read succeeds.
    await this.#app.inspectWorkspace();
    const [policy] = await Promise.all([this.loadPolicy(true), this.loadRoster(null), this.ownerTools && this.loadStructure()]);
    if (policy || lifecycleOnly && !this.#app.locked) {
      this.#resetLocal();
      this.#app.clean();
      this.#app.notice(policy ? 'Loaded current workspace and retention settings.' : 'Loaded current workspace state. Retention policy remains unavailable.',
        policy ? 'success' : 'warning');
    }
  }

  async discardDraft(): Promise<void> {
    if (!await this.#app.confirmAction({title: 'Discard this local draft?', body: 'Any forgotten server request remains uncancelled.',
      confirm: 'Discard draft', destructive: true})) return;
    this.retention = {duration: '', unit: '86400', confirmed: false};
    this.#app.clean();
    this.#app.notice(this.policy ? 'Local configuration draft discarded.' : 'Local configuration draft discarded. Current policy is still unavailable.');
  }

  // ---- lifecycle -------------------------------------------------------------
  async toggleLifecycle(): Promise<void> {
    if (!canChangeLifecycle(this.session, this.workspace) || !this.#app.mayLeave()) return;
    const workspace = this.workspace;
    const ok = await this.#app.confirmAction(workspace.archived
      ? {title: 'Reactivate workspace?', confirm: 'Reactivate workspace',
        body: `Reactivate ${workspace.name}? Content writes and admission resume, and timed cleanup continues from its remaining window.`}
      : {title: 'Archive workspace?', confirm: 'Archive workspace', destructive: true,
        body: `Archive ${workspace.name}? Context stays readable; content writes and new admission stop, and timed cleanup pauses.`});
    if (!ok) return;
    await this.#app.verify();
    if (!canChangeLifecycle(this.session, this.workspace) || this.workspace.archived !== workspace.archived) return;
    const attempt = new LifecycleAttempt(this.session, workspace);
    this.#app.pending = attempt;
    try {
      const request = attempt.request(this.session);
      const result = await this.#app.wire(attempt.path, request.body, request.proof);
      if (result?.completed !== true) throw new Error('The lifecycle response could not be verified.');
      this.#app.pending = null;
      this.frozen = true;
      this.#app.workspaceAcknowledged(attempt.archived);
      const label = attempt.archived ? 'Archive' : 'Reactivation';
      this.lifecycleAck = `${label} action confirmed. Use Refresh to read the current workspace state before another action.`;
      try {
        await this.refresh();
        this.#app.notice(`${label} action confirmed. Last read workspace state: ${this.#app.workspace?.archived ? 'Archived' : 'Active'}.`, 'success');
      } catch (error) { this.#app.notice(`${label} action confirmed. Current state refresh failed: ${message(error)}`, 'warning'); }
    } catch (error) { this.#uncertainFrom(attempt, error); }
  }

  async toggleStructure(target: StructureTarget): Promise<void> {
    const current = this.structure;
    if (!current || this.frozen || !this.ownerTools || !this.#app.writable() || !this.#app.mayLeave()) return;
    const allowed = target === 'shelves' ? current.clients_create_shelves : current.clients_create_books;
    const intent = new StructureIntent(this.session, current, target);
    if (!await this.#app.confirmAction({
      title: allowed ? `Restrict new ${target} to administrators?` : `Allow clients to create ${target}?`,
      body: `This applies to all clients with write access in ${this.workspace.name}. Existing content stays unchanged.`,
      confirm: allowed ? 'Restrict creation' : 'Allow creation',
    })) return;
    await this.changeStructure(intent);
  }

  async changeStructure(intent: StructureIntent): Promise<void> {
    if (this.#app.pending && this.#app.pending !== intent) throw new Error('Resolve the original request first.');
    await this.#app.verify();
    if (!this.ownerTools || !this.#app.writable() || this.workspace.id !== intent.workspace_id) return;
    const request = intent.request(this.session);
    this.#app.pending = intent;
    try {
      intent.receipt(await this.#app.wire(STRUCTURE + 'change', request.body, request.proof));
    } catch (error) {
      const failure = error as {status?: number; code?: string};
      if (!this.uncertain && failure.status === 409 && failure.code === 'content_conflict') {
        this.#app.pending = null;
        this.structure = null;
        this.#app.notice('Someone else changed these permissions. Review the latest settings and try again.', 'warning');
        await this.loadStructure();
        return;
      }
      this.#uncertainFrom(intent, error);
      return;
    }
    this.#app.pending = null;
    this.uncertain = null;
    this.frozen = true;
    this.structure = null;
    try {
      await this.refresh();
      this.#app.notice('Creation permissions saved.', 'success');
    } catch (error) {
      this.structureError = true;
      this.#app.notice(`Creation permissions saved. Refresh failed. ${message(error)}`, 'warning');
    }
  }

  // ---- retention -------------------------------------------------------------
  retentionDraft(): void {
    const policy = this.policy;
    if (!policy) return;
    this.#app.setDraft(JSON.stringify({workspace_id: policy.workspace_id, base_revision: policy.revision,
      duration: this.retention.duration, unit: this.retention.unit, confirm_timed_purge: this.retention.confirmed}, null, 2));
  }

  async enableRetention(): Promise<void> {
    if (!this.canManageRetention) return;
    if (this.#app.pending) throw new Error('Resolve or explicitly forget the original request first.');
    const policy = this.policy;
    if (!policy) return;
    const seconds = retentionSeconds(this.retention.duration, this.retention.unit);
    await this.changeRetention(new RetentionIntent(this.session, policy, seconds, this.retention.confirmed));
  }

  async disableRetention(): Promise<void> {
    const policy = this.policy;
    if (!policy || !this.canManageRetention || !this.#app.mayLeave()) return;
    if (!await this.#app.confirmAction({title: 'Disable timed cleanup?', confirm: 'Disable timed cleanup', destructive: true,
      body: 'Archive clocks are removed and entries return to manual retention.'})) return;
    await this.changeRetention(new RetentionIntent(this.session, policy, null, false));
  }

  /** Sends, or deliberately re-sends, one exact retention change. */
  async changeRetention(intent: RetentionIntent): Promise<void> {
    if (this.#app.pending && this.#app.pending !== intent) throw new Error('Resolve the original request first.');
    await this.#app.verify();
    if (!this.canManageRetention || intent.workspace_id !== this.workspace.id) return;
    this.#app.pending = intent;
    let saved: Policy;
    try {
      const request = intent.request(this.session);
      saved = intent.receipt(await this.#app.wire(RETENTION_CHANGE, request.body, request.proof)) as Policy;
      this.#app.pending = null;
      this.#app.clean();
      this.uncertain = null;
      this.frozen = true;
      this.retentionReceipt = `Saved revision ${saved.revision}: ${describePolicy(saved.retention_seconds)}. This is a historical receipt; use Refresh for the current policy.`;
    } catch (error) { this.#uncertainFrom(intent, error); return; }
    try {
      const receipt = this.retentionReceipt;
      const latest = await this.refresh();
      this.retentionReceipt = receipt;
      this.#app.notice(`Retention change confirmed at revision ${saved.revision}.${latest ? ' Showing current revision ' + latest.revision + '.' : ' Current policy is unavailable.'}`, 'success');
    } catch (error) { this.#app.notice(`Retention change confirmed at revision ${saved.revision}. Refresh failed: ${message(error)}`, 'warning'); }
  }

  // ---- ownership transfer ----------------------------------------------------
  async rosterPage(after: string | null): Promise<void> {
    if (!this.#app.mayLeave()) return;
    this.admin = null;
    await this.loadRoster(after);
  }

  async prepareTransfer(admin: Admin): Promise<void> {
    if (this.frozen || !this.#app.mayLeave()) return;
    if (!canTransferOwnership(this.session, this.workspace, admin)) {
      throw new Error('Only the current owner of an active workspace can transfer to another enabled workspace administrator.');
    }
    this.transfer = {delivered: false, target: ''};
    this.admin = admin;
    await this.checkTransferKey();
  }

  async checkTransferKey(): Promise<boolean> {
    const admin = this.admin, workspace = this.workspace;
    if (!admin || this.frozen || this.#app.pending || !canTransferOwnership(this.session, workspace, admin)) return false;
    const current = () => this.admin === admin && this.workspace?.id === workspace.id
      && !this.frozen && !this.#app.pending && canTransferOwnership(this.session, this.workspace, admin);
    const report = (status: 'ready' | 'missing' | 'error') => {
      if (!current()) return;
      this.transferKey = status;
      if (status !== 'ready' && this.transfer.delivered) {
        this.transfer.delivered = false;
        this.transferDraft();
      }
    };
    const ready = await this.#transferRead.run(async app => {
      let after: string | null = null;
      while (current()) {
        const page: {keys: WorkspaceKey[]; next_cursor: string | null} = await app.read('/api/v1/admin/keys/list',
          {workspace_id: workspace.id, after, limit: 100});
        if (!Array.isArray(page.keys)) throw new Error('Invalid key list.');
        if (page.keys.some(key => transferKeyReady(key, admin.id))) return true;
        if (page.next_cursor === null) return false;
        if (!page.next_cursor || typeof page.next_cursor !== 'string' || (after && page.next_cursor <= after)) {
          throw new Error('Invalid key cursor.');
        }
        after = page.next_cursor;
      }
      return false;
    }, {
      start: () => { this.transferKey = 'checking'; },
      receive: found => report(found ? 'ready' : 'missing'),
      error: () => report('error'),
    });
    return ready === true && current() && this.transferKey === 'ready';
  }

  transferDraft(): void {
    if (!this.admin) return;
    this.#app.setDraft(JSON.stringify({workspace_id: this.workspace.id, new_owner_id: this.admin.id,
      former_owner_id: this.session.identity.principal_id, delivery_confirmed: this.transfer.delivered,
      typed_confirmation: this.transfer.target}, null, 2));
  }

  async discardTransfer(): Promise<void> {
    if (!await this.#app.confirmAction({title: 'Discard transfer draft?', body: 'Discard the local ownership-transfer draft?',
      confirm: 'Discard draft', destructive: true})) return;
    this.#app.clean();
    this.admin = null;
    this.#app.notice('Local transfer draft discarded.');
  }

  async submitTransfer(): Promise<void> {
    if (this.#app.pending) throw new Error('Resolve the original request before another transfer.');
    const workspace = this.workspace, admin = this.admin;
    if (this.frozen || this.transferKey !== 'ready' || !admin || !canTransferOwnership(this.session, workspace, admin)) return;
    const attempt = new TransferAttempt(this.session, workspace, admin, this.transfer.delivered, this.transfer.target.trim());
    if (!await this.#app.confirmAction({title: 'Transfer ownership?', confirm: 'Transfer ownership', destructive: true,
      body: `Transfer ${workspace.name} (${workspace.id}) to ${admin.name} (${admin.id})? All former-owner workspace keys, including this login, will lose authority. Only the recipient’s unrestricted keys gain owner powers.`})) return;
    await this.#app.verify();
    if (this.admin !== admin || this.workspace.id !== workspace.id || !await this.checkTransferKey()) return;
    if (this.admin !== admin || this.workspace.id !== workspace.id || this.frozen || this.#app.pending
      || !canTransferOwnership(this.session, this.workspace, admin)
      || !this.transfer.delivered || this.transfer.target.trim() !== admin.id) return;
    this.#app.pending = attempt;
    try {
      const request = attempt.request(this.session);
      const result = await this.#app.wire(attempt.path, request.body, request.proof);
      if (result?.completed !== true) throw new Error('The transfer response could not be verified.');
    } catch (error) { this.#uncertainFrom(attempt, error); return; }
    this.#app.pending = null;
    this.#app.clean();
    this.frozen = true;
    this.#app.lock(`Ownership transfer confirmed for workspace ${workspace.name} (${workspace.id}). New owner: ${admin.name} (${admin.id}). All former-owner workspace keys have been revoked. Use an unrestricted key for the new owner to manage this workspace. No new secret was created. Other workspace/global roles and stored content are preserved.`);
  }

  // ---- unconfirmed writes ----------------------------------------------------
  #uncertainFrom(attempt: Attempt, error: unknown): void {
    if (this.#app.locked) return;
    const status = (error as {status?: number}).status;
    if (attempt.kind !== 'transfer' && (status === 401 || status === 403)) { this.#app.lock(message(error)); return; }
    this.frozen = true;
    this.uncertain = {attempt, error: message(error), observation: '', stage: 'pending'};
    this.#app.notice(attempt.kind === 'transfer'
      ? 'Ownership transfer is unconfirmed. No retry was sent; keep the original request.'
      : message(error) + ' The original settings request is retained.', 'warning');
  }

  /** Reads current state. An observation never attributes the outcome to the original request. */
  async compare(): Promise<void> {
    const current = this.uncertain;
    if (!current) return;
    const id = current.attempt.workspace_id;
    let text: string;
    if (current.attempt.kind === 'structure') {
      const policy = structurePolicy(await this.#app.read(STRUCTURE + 'get', {workspace_id: id}), id);
      text = `Revision ${policy.revision} · Shelves ${policy.clients_create_shelves ? 'on' : 'off'} · Books ${policy.clients_create_books ? 'on' : 'off'}`;
    } else if (current.attempt.kind === 'retention') {
      const policy = retentionPolicy(await this.#app.read(RETENTION_GET, {workspace_id: id}), id) as Policy;
      text = `Last read policy revision ${policy.revision}: ${describePolicy(policy.retention_seconds)}. The original request and base are unchanged.`;
    } else {
      const value = await this.#app.read(INSPECT, {workspace_id: id});
      const workspace = workspaceSnapshot(value, id) as Workspace;
      if (current.attempt.kind === 'transfer') {
        if (typeof value.owner_id !== 'string') throw new Error('The current owner metadata could not be verified.');
        text = `Last read owner: ${value.owner_id}. This observation does not confirm attribution or cancel the original request.`;
      } else {
        this.#app.workspaceObserved(workspace.archived);
        const state = workspace.archived ? 'Archived' : 'Active';
        this.lifecycleNote = `Last read: ${state}. Original request outcome remains unattributed.`;
        text = `Last read workspace state: ${state}. This is a state observation, not proof of this request’s outcome.`;
      }
    }
    if (this.uncertain === current) this.uncertain = {...current, observation: text};
  }

  async forget(): Promise<void> {
    const current = this.uncertain;
    if (!current) return;
    const transfer = current.attempt.kind === 'transfer';
    if (!await this.#app.confirmAction(transfer
      ? {title: 'Forget this transfer locally?', confirm: 'Forget locally', destructive: true,
        body: 'It is not cancelled and may still complete. Copy the original endpoint and target before leaving.'}
      : {title: 'Forget this local request?', confirm: 'Forget locally', destructive: true,
        body: 'It may already have completed or still complete later. This does not cancel it. Keep a copy before continuing.'})) return;
    if (!transfer) await this.#app.verify();
    this.#app.pending = null;
    this.#app.setDraft(current.attempt.body);
    this.uncertain = {...current, observation: '', stage: 'forgotten'};
  }

  async discardTransferCopy(): Promise<void> {
    const current = this.uncertain;
    if (!current || !await this.#app.confirmAction({title: 'Discard local transfer copy?', confirm: 'Discard copy', destructive: true,
      body: 'The server transfer remains uncancelled.'})) return;
    this.#app.clean();
    this.admin = null;
    this.transfer = {delivered: false, target: ''};
    this.uncertain = {...current, stage: 'discarded'};
    this.#app.notice('Local transfer copy discarded. Read current ownership with an authorized key.', 'warning');
  }

  // ---- permanent deletion ----------------------------------------------------
  async prepareDeletion(): Promise<void> {
    if (!canDeleteWorkspace(this.session, this.workspace) || !this.#app.mayLeave()) return;
    if (tracked(this.#app)) {
      this.#app.notice('Copy or explicitly forget the existing deletion tracking before preparing another deletion.', 'warning');
      return;
    }
    const workspace = this.workspace;
    const preview = deletionPreview(await this.#app.read(DELETION + 'preview', {workspace_id: workspace.id}), workspace) as Preview;
    this.frozen = true;
    this.deletion = {typed: '', confirmed: false};
    this.preview = preview;
    this.deletionDraft();
  }

  deletionDraft(): void {
    const preview = this.preview;
    if (!preview) return;
    this.#app.setDraft(JSON.stringify({unsubmitted: true, workspace_id: preview.workspace_id,
      lifecycle_revision: preview.lifecycle_revision, confirmation: this.deletion.typed, confirmed: this.deletion.confirmed}, null, 2));
  }

  async cancelDeletion(): Promise<void> {
    // Cancellation is local. A failed inspection must never leave a
    // previously confirmed deletion ready to submit.
    this.preview = null;
    this.deletion = {typed: '', confirmed: false};
    this.#app.clean();
    await this.refresh();
  }

  async submitDeletion(): Promise<void> {
    if (this.#app.pending || tracked(this.#app)) throw new Error('Resolve or explicitly forget the existing deletion tracking first.');
    await this.#app.verify();
    const intent = new WorkspaceDeletionIntent(this.session, this.workspace, this.preview, this.deletion.typed, this.deletion.confirmed);
    await startDeletion(this.#app, intent);
  }
}
