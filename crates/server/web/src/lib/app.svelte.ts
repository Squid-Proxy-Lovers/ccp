// SPDX-License-Identifier: AGPL-3.0-or-later
// Session, navigation and write-safety state for the whole panel.
//
// Invariants carried over from the original panel:
// - every request first re-reads the browser session and locks the page if its
//   signature (instance, key, principal, scope, CSRF token) changed;
// - navigation and session adoption bump `generation`; stale responses are dropped;
// - an uncertain write (`pending`) or unsaved edit (`dirty`) blocks leaving;
// - no key, draft or session data is written to browser storage.
import {SupersededRead, isSupersededRead} from './readTask.js';
import {ViewReloads} from './viewReload.js';
import {viewScope} from './viewScope.js';
import {releaseAction} from './actionOwner.js';
import {verifySession, reportActivity, sessionRequest, adoptSession, creationRecovery} from './sessionRequests.js';
import {discardAndSignIn, lockedSignInBlocked} from './lockedSignIn.js';
import {identityKey, takeFragment, wire, canWrite} from './model.js';
import {acquireDraft, dropDraft, peekDraft, hasAnyDraftContent, draftLabels, recoveryText as draftsRecoveryText} from './drafts.js';
import {createWorkspaceFlow, ownerProvisioning} from './workspaceCreate.js';
import {runSignOut, runLogin, runIdentitySwitch, hashSwitchBlocked, unsavedWorkSummary} from './identitySwitch.js';
import {approveRetainedLink} from './retainedLink.js';
import {hasUnsavedWork} from './unsavedWork.js';
import {clearedSessionState} from './sessionReset.js';
import {notice, clearToasts, copyText, bindNoticeScope} from './notify.svelte';
import {confirmAction} from './ui/confirm.svelte';
import {isInstanceView} from './instanceViews.js';
import {oauthPath, reviewProvider} from './oauth.js';
import type {Session, Workspace, PendingWork, View, AccessSecret, ServerUpdates} from './types';

interface WorkspacePage { workspaces: Workspace[]; next_cursor: string | null }
interface Inspection { workspace: Workspace; owner_id: string | null; [key: string]: unknown }
export interface CreatedWorkspace { workspace_id: string; owner_key: string }

const NO_OPERATION_ID = ['lifecycle', 'security', 'transfer', 'admission', 'enrollment', 'client_access'];

export class App {
  #session = $state.raw<Session | null>(null);
  get session(): Session | null { return this.#session; }
  set session(value: Session | null) {
    // Initial sign-in, same-key recovery and adoption all preserve the session
    // object for in-flight calls, while live permission changes remain reactive.
    if (value) {
      const identity = $state(value.identity);
      value.identity = identity;
      // Keep the same raw object for session-bound work while updating the
      // account menu and any open details dialog when the deadline moves.
      const expiry = $state({at: value.expires_at});
      Object.defineProperty(value, 'expires_at', {
        enumerable: true, configurable: true,
        get: () => expiry.at,
        set: (next: number) => { expiry.at = next; },
      });
    }
    this.#session = value;
  }
  workspace = $state.raw<Workspace | null>(null);
  inspection = $state.raw<Inspection | null>(null);
  workspaces = $state.raw<Workspace[]>([]);
  workspacesNext = $state<string | null>(null);
  workspacesAfter = $state<string | null>(null);
  workspaceListFailed = $state(false);
  view = $state<View>('overview');
  accessStart: 'clients' | 'invitations' = 'clients';
  generation = $state(0);
  /** Session replacement/reset, separate from stale-read generations. */
  sessionEpoch = $state(0);
  dirty = $state(false);
  navigationBlocked = $state(false);
  draft = $state('');
  pending = $state.raw<PendingWork | null>(null);
  locked = $state(false);
  lockMessage = $state('');
  busy = $state(false);
  busyKey = $state('');
  actionOwner = $state.raw<object | null>(null);
  #nextView: {view: View; start: 'clients' | 'invitations'; epoch: number; generation: number} | null = null;
  activationOwner = $state.raw<object | null>(null);
  booted = $state(false);
  /** True while a new session loads its workspaces and opens the first view. */
  activating = $state(false);
  /** Requests in flight, for the header progress bar. */
  inflight = $state(0);
  /** Bumped only when session adoption must remount the current view. */
  refreshTick = $state(0);
  /** Workspace deletion tracking survives sign-out until explicitly cleared. */
  deletion = $state.raw<{reference: PendingWork; [key: string]: unknown} | null>(null);
  /** One-time owner key from workspace creation; shown until dismissed. */
  createdWorkspace = $state.raw<CreatedWorkspace | null>(null);
  /** Creation form drafts keyed by form, kept across navigation (not DOM). */
  drafts = $state<Record<string, Record<string, string>>>({});
  /** Includes acknowledgement and verification; independent of the action busy slot. */
  workspaceCreates = $state(0);
  /** Access writes settle even after their originating component is destroyed. */
  accessWrites = $state(0);
  accessSecret = $state.raw<AccessSecret | null>(null);
  #fragmentKey = '';
  #reloads = new ViewReloads();

  isCurrent(): boolean { return true; }

  get waitingForWorkspaceCreate(): boolean { return lockedSignInBlocked(this); }

  forView(isMounted: () => boolean = () => true): App & {notice: typeof notice; copyText: typeof copyText; confirmAction: typeof confirmAction; wire: typeof wire; effect: (callback: () => void) => void; dispose: () => void} {
    return viewScope(this, {notice, copyText, confirmAction, wire, effect: (callback: () => void) => callback()}, isMounted);
  }

  /** Persistent models and operation facts outlive a component, not a session. */
  forSession(): ViewApp { return this.forView(); }

  get instanceScope(): boolean { return this.session?.identity.scope.kind === 'instance'; }
  // The optional updates API belongs to the instance. Don't carry a
  // previously observed release or capability into a replacement session.
  #updates = $state.raw<{epoch: number; status: ServerUpdates} | null>(null);
  get serverUpdates(): ServerUpdates | null {
    return this.instanceScope && !this.locked && this.#updates?.epoch === this.sessionEpoch ? this.#updates.status : null;
  }
  get offeredUpdate(): string | null {
    const status = this.serverUpdates;
    return status?.available && status.state === 'idle' && !status.error ? status.latest : null;
  }
  observeUpdate(status: ServerUpdates | null): void {
    this.#updates = status && this.instanceScope && !this.locked ? {epoch: this.sessionEpoch, status} : null;
  }
  writable = (): boolean => Boolean(this.session && this.workspace && canWrite(this.session, this.workspace));

  // ---- drafts -------------------------------------------------------------
  setDraft(text: string): void { this.dirty = true; this.draft = text; }
  clean(): void { this.dirty = false; this.draft = ''; this.navigationBlocked = false; }
  formDraft(key: string): Record<string, string> { return acquireDraft(this.drafts, key); }
  /** Reads a form draft without creating it, for a check that must not mutate during render. */
  peekFormDraft(key: string): Record<string, string> { return peekDraft(this.drafts, key); }
  dropFormDraft(key: string): void { dropDraft(this.drafts, key); }
  get hasFormDrafts(): boolean { return hasAnyDraftContent(this.drafts); }
  /** True once something would be lost by leaving this identity (sign-out,
   * or signing in as a different key): a kept draft, or an undismissed
   * one-time owner key. See lib/unsavedWork.js -- shared with beforeunload
   * and LockedView's own discard decision. */
  get hasUnsavedIdentityWork(): boolean { return hasUnsavedWork({drafts: this.drafts, createdWorkspace: this.createdWorkspace}) || this.accessSecret !== null; }
  // The deletion tracker already retains its original request across sign-in.
  // Only include work the user would actually discard in the recovery field.
  get recoveryRequest(): PendingWork | null {
    return this.pending === this.deletion?.reference ? null : this.pending;
  }
  recoveryText(): string { return draftsRecoveryText(this.recoveryRequest, this.draft, this.drafts); }

  get canResumeDrafts(): boolean {
    return Boolean(this.locked && this.session && (this.draft || this.hasFormDrafts)
      && !this.recoveryRequest && !this.createdWorkspace && !this.accessSecret);
  }

  /** A submitted deletion stays in the tracker. Everything else needs a
   * separate recovery decision before a different identity can take over. */
  get canSignInAgain(): boolean {
    return this.locked && !this.waitingForWorkspaceCreate && !this.dirty && !this.draft
      && !this.hasUnsavedIdentityWork && !this.recoveryRequest;
  }

  mayLeave(): boolean {
    // Show one warning in the header so the editor's actions stay reachable.
    this.navigationBlocked = Boolean(this.dirty || this.pending);
    return !this.navigationBlocked;
  }

  // ---- session ------------------------------------------------------------
  lock(message: string): void {
    this.navigationBlocked = false;
    this.locked = true;
    this.lockMessage = message;
    this.generation += 1;
    // The locked screen states the reason; older toasts no longer apply.
    clearToasts();
  }

  get lockAdvice(): string {
    const request = this.recoveryRequest;
    if (!request) return '';
    if (request.kind === 'transfer') {
      return 'Do not retry the transfer. Your owner keys may already be revoked. Ask the new owner, an instance admin or the server operator to check ownership. Discarding this copy cannot cancel the transfer.';
    }
    return NO_OPERATION_ID.includes(request.kind ?? '')
      ? 'This request has no operation ID. Keep the endpoint and target, then check the server before trying again. Discarding this copy cannot cancel the request.'
      : 'The server may have saved this change. Keep the original request to check its status. Discarding this copy cannot cancel it.';
  }

  reset(): void {
    Object.assign(this, clearedSessionState());
    this.generation += 1;
    releaseAction(this);
    this.activationOwner = null;
    this.activating = false;
    this.sessionEpoch += 1;
    clearToasts();
  }

  async reportActivity(session: Session): Promise<void> {
    await reportActivity(this, {wire, lock: (message: string) => this.lock(message)}, session);
  }

  async verify(): Promise<Session> {
    return verifySession(this, {wire, lock: (message: string) => this.lock(message)});
  }

  /** Session/write ordering lives in the plain, behaviourally tested flow. */
  async request<T = any>(path: string, body?: unknown, confirmed?: (data: T) => string): Promise<T> {
    return sessionRequest(this, {wire, lock: (message: string) => this.lock(message)}, path, body, confirmed);
  }

  /** Read errors from an obsolete generation are cancellation, never UI failure. */
  async read<T = any>(path: string, body?: unknown, isCurrent: () => boolean = () => true): Promise<T> {
    const generation = this.generation, session = this.session, epoch = this.sessionEpoch;
    try { return await sessionRequest(this, {wire, lock: (message: string) => this.lock(message)}, path, body, undefined, true, isCurrent); }
    catch (error) {
      if (generation !== this.generation || session !== this.session || epoch !== this.sessionEpoch) throw new SupersededRead();
      throw error;
    }
  }

  registerReload(reload: () => Promise<void>): () => void { return this.#reloads.register(this, reload); }

  // The next page can already be visible while its metadata is loading.
  // Retain only the last destination, never a write or an old view callback.
  async requestView(view: View, start: 'clients' | 'invitations' = 'clients'): Promise<void> {
    if (!this.session || this.locked) return;
    if (!this.busy) {
      await this.run(() => this.navigate(view, start), 'nav:' + view);
    } else if (this.busyKey === 'verify' || this.busyKey === 'switch' || this.busyKey === 'refresh'
      || this.busyKey.startsWith('nav:') || this.busyKey.startsWith('open:')) {
      this.#nextView = {view, start, epoch: this.sessionEpoch, generation: this.generation};
    }
  }

  private takeNextView() {
    const next = this.#nextView;
    this.#nextView = null;
    return next;
  }

  /** Serialises user actions. Controls stay focusable; `busyKey` marks which one is working. */
  async run(action: () => unknown, key = 'action'): Promise<void> {
    if (this.busy) return;
    const owner = {};
    this.actionOwner = owner;
    this.#nextView = null;
    this.busy = true;
    this.busyKey = key;
    let finished = false;
    try { await action(); finished = true; }
    catch (error) { if (this.actionOwner === owner && !this.locked && !isSupersededRead(error)) notice((error as Error).message, 'destructive'); }
    finally {
      if (this.actionOwner === owner) {
        const next = this.takeNextView();
        releaseAction(this);
        if (finished && next && this.session && !this.locked
          && this.sessionEpoch === next.epoch && this.generation === next.generation) {
          await this.requestView(next.view, next.start);
        }
      }
    }
  }
  working(key: string): boolean { return this.busy && this.busyKey === key; }

  async activate(session: Session): Promise<void> {
    const owner = {};
    this.activationOwner = owner;
    this.activating = true;
    try { await this.#activate(session); }
    finally {
      if (this.activationOwner === owner) { this.activationOwner = null; this.activating = false; }
    }
  }

  async #activate(session: Session): Promise<void> {
    // The admitted login/boot action owns initial loading in the new session.
    // An unrelated previous action must never lend it a serialization slot.
    if (!['login', 'boot'].includes(this.busyKey)) releaseAction(this);
    this.generation += 1;
    this.sessionEpoch += 1;
    // Retire the previous sign-in attempt's notices only after authentication succeeds.
    clearToasts();
    this.session = session;
    this.locked = false;
    this.lockMessage = '';
    this.workspace = null;
    this.inspection = null;
    this.workspaces = [];
    this.workspacesNext = null;
    this.workspacesAfter = null;
    this.workspaceListFailed = false;
    this.accessStart = 'clients';
    this.view = session.identity.scope.kind === 'instance' ? 'workspaces' : 'overview';
    await this.loadWorkspaces();
    if (session !== this.session) return;
    if (session.identity.scope.kind === 'workspace') {
      const scoped = this.workspaces.find(item => item.id === session.identity.scope.workspace_id) ?? this.workspaces[0];
      if (scoped) await this.openWorkspace(scoped, 'overview');
    }
  }

  async signInAgain(key: string): Promise<void> {
    if (!this.canSignInAgain) throw new Error('Review your local work before signing in.');
    const {session, generation, actionOwner, deletion} = this;
    const next: Session = await wire('/api/v1/admin/session/login', JSON.stringify({key}), 'login');
    if (!this.canSignInAgain || this.session !== session || this.generation !== generation
      || this.actionOwner !== actionOwner || this.deletion !== deletion) return;
    // Retire the previous workspace and any pending deletion reference. Keep
    // the receipt and the current login's busy slot while loading the new view.
    Object.assign(this, clearedSessionState());
    await this.activate(next);
  }

  /** Resume the previous view only after checking the same key and scope.
   * A pending server write or an undismissed credential requires its own decision. */
  async resumeDrafts(key: string): Promise<void> {
    const previous = this.session, generation = this.generation, owner = this.actionOwner;
    const current = () => this.canResumeDrafts && !this.waitingForWorkspaceCreate
      && this.session === previous && this.generation === generation && this.actionOwner === owner;
    if (!previous || !current()) throw new Error('Review your local work before signing in.');
    const next: Session = await wire('/api/v1/admin/session/login', JSON.stringify({key}), 'login');
    if (!current()) return;
    if (identityKey(next) !== identityKey(previous)) {
      throw new Error('Use the same admin key to resume this draft.');
    }

    const workspaceId = this.workspace?.id;
    if (workspaceId) {
      const info: Inspection = await wire('/api/v1/admin/workspaces/inspect', JSON.stringify({workspace_id: workspaceId}), next.csrf_token);
      if (!current()) return;
      if (info.workspace?.id !== workspaceId) throw new Error('Couldn’t confirm the original workspace.');
      this.workspace = info.workspace;
      this.inspection = info;
    }

    // Mounted forms already own records in drafts. Move the active editor's
    // recovery copy there too, so a remount can read a fresh revision first.
    if (this.draft) {
      this.drafts[`saved:${crypto.randomUUID()}`] = {
        text: this.draft, view: this.view,
        label: this.view === 'context' ? 'Context draft' : this.view.endsWith('guidance') ? 'Guidance draft' : 'Saved draft',
        workspaceId: this.view === 'global-guidance' ? '' : workspaceId ?? '',
      };
    }
    this.clean();
    // A tracked deletion survives in this.deletion, never as a retryable write.
    this.pending = null;
    adoptSession(this, next);
  }

  /** A new identity must never see a previous one's creation drafts or
   * owner key. Only clears them once the session request actually succeeds
   * (never before), so a rejected key leaves the current identity's forms
   * exactly as they were -- nothing orphaned, nothing silently lost. */
  async login(key: string): Promise<void> {
    const owner = this.actionOwner, previous = this.session;
    await runLogin({
      isCurrent: () => this.actionOwner === owner && this.session === previous,
      request: () => wire('/api/v1/admin/session/login', JSON.stringify({key}), 'login'),
      clearForNewIdentity: () => { this.drafts = {}; this.createdWorkspace = null; this.accessSecret = null; },
      activate: session => this.activate(session as Session),
    });
  }

  async signOut(): Promise<void> {
    if (!this.mayLeave()) return;
    const owner = this.actionOwner, previous = this.session;
    await runSignOut({
      isCurrent: () => this.actionOwner === owner && this.session === previous,
      hasUnsavedWork: () => this.hasUnsavedIdentityWork,
      confirm: () => confirmAction({
        title: 'Discard local work?',
        body: `Signing out discards ${unsavedWorkSummary(draftLabels(this.drafts), this.createdWorkspace !== null, this.accessSecret !== null, this.accessSecret?.kind === 'enrollment_link')}. Copy anything you need first.`,
        confirm: 'Discard and sign out', destructive: true,
      }),
      verify: () => this.verify(),
      logout: session => wire('/api/v1/admin/session/logout', '{}', (session as Session).csrf_token),
      reset: () => {
        this.reset();
        notice(previous?.discord?.member
          ? 'Signed out of CCP.'
          : 'Signed out of this browser session. Your underlying key remains valid until revoked or expired.');
      },
    });
  }

  // ---- workspaces and navigation -----------------------------------------
  async loadWorkspaces(after: string | null = null): Promise<void> {
    const session = this.session, generation = this.generation;
    const query = new URLSearchParams({limit: '32'});
    if (after) query.set('after', after);
    try {
      const data = await this.read<WorkspacePage>(`/api/v1/admin/workspaces?${query}`);
      if (session !== this.session || generation !== this.generation) return;
      this.workspaces = data.workspaces;
      this.workspacesNext = data.next_cursor;
      this.workspacesAfter = after;
      this.workspaceListFailed = false;
    } catch (error) {
      if (session === this.session && generation === this.generation) this.workspaceListFailed = true;
      throw error;
    }
  }

  async approveAccessNavigation(action: string): Promise<boolean> {
    return approveRetainedLink(this, confirmAction, action);
  }

  async openWorkspace(workspace: Workspace, view: View = isInstanceView(this.view) ? 'overview' : this.view): Promise<void> {
    const retained = workspace.id === this.workspace?.id && view === this.view;
    if (retained) { await this.refreshView(); return; }
    // The same workspace can still leave an edited global board for Overview.
    if (!this.mayLeave() || !await this.approveAccessNavigation('Open workspace')) return;
    this.generation += 1;
    if (workspace.id !== this.workspace?.id) this.inspection = null;
    this.accessStart = 'clients';
    this.workspace = workspace;
    this.view = view;
    await this.inspectWorkspace();
  }

  async inspectWorkspace(): Promise<void> {
    if (!this.workspace) return;
    const session = this.session;
    const info = await this.read<Inspection>('/api/v1/admin/workspaces/inspect', {workspace_id: this.workspace.id});
    if (session !== this.session) return;
    this.workspace = info.workspace;
    this.inspection = info;
  }

  /** A fresh operation scope for the destination; unmount retires the old view. */
  clearWorkspace(): ViewApp {
    this.workspace = null;
    this.inspection = null;
    this.view = this.instanceScope ? 'workspaces' : 'overview';
    this.generation += 1;
    return this.forSession();
  }

  /** Refresh metadata without replacing mounted form state or focus. */
  async refreshView(): Promise<void> {
    if (!this.mayLeave() || !await this.approveAccessNavigation('Refresh')) return;
    this.generation += 1;
    const generation = this.generation, session = this.session;
    let metadataError: unknown;
    try {
      if (this.view === 'identity' || this.view === 'updates' || this.view === 'server' || (this.view === 'workspaces' && this.#reloads.has(this))) await this.verify();
      else if (this.view === 'workspaces' || !this.workspace) await this.loadWorkspaces(this.workspacesAfter);
      else await this.inspectWorkspace();
    } catch (error) { metadataError = error; }
    if (this.locked || generation !== this.generation || session !== this.session) {
      if (metadataError) throw metadataError;
      return;
    }
    await this.#reloads.run(this);
    if (generation !== this.generation || session !== this.session) throw new SupersededRead();
    if (metadataError) throw metadataError;
  }

  /** Switch view inside the current workspace (or a global view). */
  async navigate(view: View, accessStart: 'clients' | 'invitations' = 'clients'): Promise<void> {
    if (view === this.view) return;
    if (!this.mayLeave() || !await this.approveAccessNavigation('Navigate')) return;
    this.generation += 1;
    this.accessStart = view === 'access' ? accessStart : 'clients';
    this.view = view;
    if (isInstanceView(view)) return;
    if (this.workspace) await this.inspectWorkspace();
  }

  /**
   * `submitted` is the exact draft object the caller read `name`/`owner`
   * from; it is only dropped if it is still the live draft for `draftKey`
   * on acknowledgement, before the session check right after the create
   * (or on a normal request completion) -- never a
   * replacement draft typed while this was in flight. Blocked (returns
   * `null`) while the previous create's one-time owner key is still on
   * screen: creating a second workspace would otherwise silently overwrite
   * and lose it, and there is no safe default to ask for instead.
   */
  async createWorkspace(name: string, owner: string, draftKey: string, submitted: Record<string, string>, firstOwnerFor?: string): Promise<CreatedWorkspace | null> {
    const session = this.session;
    if (firstOwnerFor !== undefined && (!this.instanceScope || this.view !== 'settings'
      || !firstOwnerFor || this.workspace?.id !== firstOwnerFor || this.inspection?.workspace.id !== firstOwnerFor
      || this.inspection.owner_id !== null || this.pending || this.dirty)) {
      throw new Error('Refresh Settings and check the current owner before appointing one.');
    }
    const path = firstOwnerFor ? '/api/v1/admin/workspaces/first-owner' : '/api/v1/admin/workspaces/create';
    const outcome = await createWorkspaceFlow({
      activity: this,
      hasUndismissedOwnerKey: () => this.createdWorkspace !== null,
      drafts: this.drafts, key: draftKey, submitted,
      // Only reached once the owner-key block is known not to apply, so this
      // never fires a "Creating workspace…" toast for a request never sent.
      request: confirmed => {
        const provisioning = ownerProvisioning(owner, submitted);
        if (!firstOwnerFor) notice('Creating workspace. If the response is lost, refresh the list before repeating.');
        const target = firstOwnerFor ? {workspace_id: firstOwnerFor} : {name};
        return this.request<CreatedWorkspace>(path, {...target, ...provisioning}, confirmed);
      },
      // Runs on acknowledgement, before another await or view/lock check:
      // the owner key must surface even if the post-write check cannot finish.
      confirmedText: data => {
        this.createdWorkspace = data as CreatedWorkspace;
        return creationRecovery(path, data as {workspace_id?: string});
      },
    });
    if (outcome.blocked) return null;
    if (!outcome.ok) {
      if (firstOwnerFor && session === this.session && !this.locked) {
        this.inspection = null;
        throw new Error('Appointment unconfirmed. Refresh Settings to check ownership before trying again.');
      }
      throw outcome.error;
    }
    const result = outcome.result as CreatedWorkspace;
    if (session !== this.session) return null;
    // Acknowledgement already surfaced the key; a dismissal must stay final.
    if (firstOwnerFor) this.inspection = null;
    try {
      if (firstOwnerFor) await this.inspectWorkspace();
      else await this.loadWorkspaces();
    } catch (error) {
      if (session !== this.session) return null;
      if (this.locked) this.lock(creationRecovery(path, result));
      else if (firstOwnerFor) notice('Owner appointed. Save the key, then refresh Settings.', 'warning');
      else notice(`Workspace created. Copy its owner key privately before navigating away. Workspace list refresh failed: ${(error as Error).message}`, 'warning');
    }
    return result;
  }

  workspaceAcknowledged(archived: boolean): void {
    if (this.workspace) this.workspace = {...this.workspace, archived};
  }
  workspaceObserved(archived: boolean): void {
    if (this.workspace) this.workspace = {...this.workspace, archived};
  }

  // ---- boot ---------------------------------------------------------------
  async boot(): Promise<void> {
    const returning = ['#oauth-login', '#oauth-account', '#oauth-denied'].find(marker => marker === location.hash);
    this.#fragmentKey = takeFragment(location, history);
    window.addEventListener('beforeunload', event => {
      if (this.dirty || this.pending || this.deletion || this.hasUnsavedIdentityWork) { event.preventDefault(); event.returnValue = ''; }
    });
    window.addEventListener('focus', () => {
      if (this.session && !this.locked && !this.busy) void this.run(() => this.verify(), 'verify');
    });
    window.addEventListener('hashchange', () => this.#hashLogin());
    await this.run(async () => {
      try {
        if (this.#fragmentKey) {
          const key = this.#fragmentKey;
          this.#fragmentKey = '';
          await this.login(key);
        } else if (returning === '#oauth-login') {
          let session: Session;
          try { session = await wire(oauthPath + 'finish', '{}', 'login'); }
          catch (error) {
            notice((error as {status?: number}).status === 403
              ? 'Sign-in was declined. Ask the workspace owner to check your access.'
              : 'Sign-in could not be confirmed. Try again or ask the workspace owner about access.', 'warning');
            return;
          }
          await this.activate(session);
        } else {
          try { await this.activate(await wire('/api/v1/admin/session')); }
          catch (error) { if ((error as {status?: number}).status !== 401) notice((error as Error).message, 'destructive'); }
          if (returning === '#oauth-denied' || (returning === '#oauth-account' && !this.session)) {
            notice(this.session
              ? 'Connection canceled or unavailable. Check the provider setup and your membership.'
              : 'Sign-in canceled or unavailable. Check your membership and roles, or ask the workspace owner about access.', 'warning');
          } else if (returning === '#oauth-account') {
            await reviewProvider(this.forSession());
          }
          if (this.session && !this.locked && returning) {
            await this.navigate('identity');
          }
        }
      } finally { this.booted = true; }
    }, 'boot');
  }

  #hashLogin(): void {
    if (!new URLSearchParams(location.hash.slice(1)).has('key')) return;
    const key = takeFragment(location, history);
    if (!key) { notice('Invalid login fragment. Enter your key manually.', 'warning'); return; }
    if (hashSwitchBlocked(this.busy, this.locked, this.mayLeave())) {
      notice('The login link was removed from this URL. Finish or discard local work, then open your saved link again.', 'warning');
      return;
    }
    // Runs the ask (if there is unsaved work), the request and the identity
    // comparison all under busyKey 'login', so forms stay frozen for the
    // whole decision and a window-focus verify cannot start while the
    // confirm dialog is open or claim the single busy slot out from under it.
    void this.run(() => this.hashKeySwitch(key), 'login');
  }

  /**
   * A hash-key sign-in while already signed in. The key is opaque, so which
   * identity it holds cannot be known before the request; if there is
   * unsaved work, this asks BEFORE sending anything, since the server
   * replaces the session cookie on every successful login (same identity or
   * not) and a decline must truly send nothing. Once sent, a successful
   * result is compared by stable identity only (never the CSRF/session
   * token, which always differs): the same identity adopts the new
   * session/CSRF and keeps every draft and the owner key; a different one
   * clears them, then activates. See lib/identitySwitch.js.
   */
  async hashKeySwitch(key: string): Promise<void> {
    const owner = this.actionOwner, previous = this.session;
    const current = () => this.actionOwner === owner && this.session === previous;
    let adopted: Session | null = null;
    const outcome = await runIdentitySwitch({
      isCurrent: current,
      hasUnsavedWork: () => this.hasUnsavedIdentityWork,
      confirm: () => confirmAction({
        title: 'Replace the current session?',
        body: `Signing in with this link replaces your current session and discards ${unsavedWorkSummary(draftLabels(this.drafts), this.createdWorkspace !== null, this.accessSecret !== null, this.accessSecret?.kind === 'enrollment_link')}. Copy anything you need first.`,
        confirm: 'Sign in and discard', destructive: true,
      }),
      request: () => wire('/api/v1/admin/session/login', JSON.stringify({key}), 'login'),
      sameIdentity: session => Boolean(this.session) && identityKey(session as Session) === identityKey(this.session as Session),
      adoptSession: session => { adopted = session as Session; adoptSession(this, session); },
      clearForNewIdentity: () => { this.drafts = {}; this.createdWorkspace = null; this.accessSecret = null; },
      activate: session => this.activate(session as Session),
    });
    if (outcome === 'same' && this.session === adopted) notice('Already signed in with this key.');
    else if (outcome === 'declined' && current()) notice('The login link was removed from this URL. Finish or discard local work, then open your saved link again.', 'warning');
  }

  async discardAndSignIn(): Promise<void> {
    await discardAndSignIn(this, confirmAction, () => this.reset());
  }
}

export type ViewApp = ReturnType<App['forView']>;
export const app = new App();
bindNoticeScope(() => app.forSession().notice);
