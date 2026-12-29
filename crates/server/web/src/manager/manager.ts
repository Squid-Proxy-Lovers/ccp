// SPDX-License-Identifier: AGPL-3.0-or-later
import type {App} from '../lib/app.svelte';
import {isInstanceView} from '../lib/instanceViews.js';
import {hasPermission, invitationPage, isStrictUuid} from '../lib/model.js';
import type {Workspace} from '../lib/types';
import type {Invitation} from '../views/access/actions';
import type {Overview} from '../views/overview/types';
import {creationConfirmedText} from '../views/context/creationConfirm.js';

export const providers = {claude: 'Claude', codex: 'OpenAI', codex_cli: 'Codex CLI', chatgpt: 'ChatGPT'};
export type Provider = keyof typeof providers;
export type Change = 'create_workspace' | 'create_shelf';
export type Read = 'overview' | 'invitations' | 'workspaces';
export const skills = ['grants', 'guidance', 'invitations', 'shelves', 'workspaces'] as const;
export type Skill = typeof skills[number];
export type Plan = Read | Change | Skill | 'unknown';
export type Link = {provider: Provider; nonce: string};
export type Summary = {
  title: string; details: string; warning?: string; next?: string | null;
  counts?: {label: string; value: number}[];
  access?: {active: number; pending: number};
  invitations?: {kind: string; access: string; suffix: string}[];
};
export const efforts = ['low', 'medium', 'high'] as const;
export type Effort = typeof efforts[number];
export type ManagerPreferences = ChatPreferences & {
  shortcutsOnly: boolean; pin: boolean; enterSends: boolean; effort: Effort;
};
export const endpoint = '/api/v1/admin/manager';

export function native(provider: Provider) {
  return provider === 'codex_cli';
}

// There is no free-text field on the provider wire. Only these topic names, in
// canonical order, can leave the tab. Never split links, IDs or keys into words.
const vocabulary = {
  access: 'access permissions permission', active: 'active', archived: 'archived',
  books: 'book books', clients: 'client clients', create: 'add create make new start',
  design: 'design', entries: 'entries entry', expiring: 'expire expires expiration expiring',
  grants: 'grant grants', guidance: 'guidance',
  instance: 'instance server', invitations: 'invitation invitations invite invites links',
  list: 'list which show', open: 'open unused', overview: 'summary overview status how many',
  pending: 'pending outstanding', reviews: 'reviews review', setup: 'setup configure organize',
  shelves: 'shelves shelf', workspaces: 'workspaces workspace',
};

export function preview(text: string): string[] {
  const words = text.toLowerCase().trim().split(/\s+/).map(word => word.replace(/[?.,!]$/, ''));
  const match = new Set(words);
  if (words.some((word, i) => word === 'set' && words[i + 1] === 'up')) match.add('setup');
  return Object.entries(vocabulary).filter(([, aliases]) => aliases.split(' ').some(word => match.has(word)))
    .map(([topic]) => topic);
}

export function activeWorkspace(app: App) {
  return isInstanceView(app.view) ? null : app.workspace;
}

// Remount and forget the conversation when identity, scope or authority changes.
export function managerScope(app: App) {
  const who = app.session?.identity;
  return JSON.stringify([app.sessionEpoch, activeWorkspace(app)?.id, activeWorkspace(app)?.archived,
    who?.scope, who?.permissions, who?.key_restricted, app.session?.manager, app.session?.manager_chat, app.session?.manager_chatgpt]);
}

// A navigation retires pending operations even when the conversation stays in scope.
export function managerKey(app: App) {
  return JSON.stringify([managerScope(app), app.generation, app.view]);
}

export type ChatTurn = {role: 'user' | 'assistant'; content: string};
export type ReplyStyle = 'concise' | 'balanced' | 'detailed';
export interface ChatPreferences {
  style: ReplyStyle;
  includeWorkspace: boolean;
}

// The host knows which adapter it serves. Never ask a model to guess its identity.
export function modelInfo(localName: string | undefined, local: boolean, provider: string, effort: Effort = 'medium') {
  const name = localName?.trim();
  if (provider) {
    const model = provider === providers.claude ? 'Claude Sonnet 5.6' : 'GPT-6.3 Astra';
    return {label: model, description: `${provider} uses ${model} at ${effort} effort to route tasks. Delegated tasks require a separate brief.`};
  }
  if (!local) return {label: 'Shortcuts only', description: 'CCP is using its built-in shortcuts. No AI model is active.'};
  return {
    label: name || 'Local AI (name unavailable)',
    description: name ? `I’m using ${name} on this CCP server. Workspace counts come directly from CCP.`
      : 'I’m running on this CCP server. The operator hasn’t set a model name.',
  };
}

export const taskRoles = {
  planner: {name: 'Planner', hint: 'Turn a goal into a plan with milestones and acceptance checks.'},
  reviewer: {name: 'Reviewer', hint: 'Check a proposal for gaps and suggest fixes.'},
  researcher: {name: 'Researcher', hint: 'Separate evidence from assumptions and identify open questions.'},
  analyst: {name: 'Analyst', hint: 'Compare options or design a measurable experiment.'},
};
export type TaskRole = keyof typeof taskRoles;
export type Brief = {role: TaskRole; brief: string};

export function canDelegate(app: App, link: Link | null) {
  if (link?.provider !== 'chatgpt' || !canSignIn(app)) return false;
  const workspace = activeWorkspace(app);
  return app.instanceScope ? !workspace : !!workspace && !workspace.archived;
}

export function briefError(brief: string) {
  if (!brief.trim()) return 'Describe the task.';
  if (new TextEncoder().encode(brief.trim()).length > 2000) return 'Shorten the brief to 2,000 bytes or less.';
  if (!chatSafe(brief.trim())) return 'Use plain text. Remove links, keys, private codes and markup.';
  return '';
}

// An excerpt is always chosen explicitly, marked as partial and editable.
export function reviewExcerpt(text: string) {
  const label = 'Review this excerpt from a longer draft.\n\n';
  let size = label.length;
  let result = '';
  const encoder = new TextEncoder();
  for (const char of text.replace(/^Review this draft and identify gaps\.\s*/, '').trim()) {
    size += encoder.encode(char).length;
    if (size > 1996) break;
    result += char;
  }
  return label + result.trimEnd() + '…';
}

export function suggestTask(text: string): Brief {
  const role = /\b(review|reviewer|critique|audit|evaluate)\b/i.test(text) ? 'reviewer'
    : /\b(research|researcher|evidence|synthesi[sz]e)\b/i.test(text) ? 'researcher'
    : /\b(analy[sz]e|analyst|compare|experiment|benchmark)\b/i.test(text) ? 'analyst' : 'planner';
  return {role, brief: text.replace(/^\/?delegate\b\s*:?\s*/i, '').trim()};
}

export type AppliedTemplate = {name: string; variables: Record<string, string>};

// Generate an editable handoff from the user's fields only. No stored content
// or workspace metadata is included, even after a successful template write.
export function templateBrief({name, variables}: AppliedTemplate): Brief {
  if (name === 'research-handoff') return {role: 'researcher',
    brief: 'Draft a research brief on ' + (variables.topic || 'the investigation')
      + '. Include the decision to make, key questions, scope and the evidence needed. Flag unknowns.'};
  if (name === 'code-review') return {role: 'reviewer',
    brief: 'Create a review checklist for ' + (variables.scope || 'the current changes')
      + '. Cover correctness, architecture, tests and performance. Include a way to verify each finding.'};
  const parameters = [variables.runs && 'Runs per experiment: ' + variables.runs,
    variables.eval_command && 'Evaluation command: ' + variables.eval_command,
    variables.noise_floor && 'Baseline variability: ' + variables.noise_floor,
    variables.constraints && 'Constraints: ' + variables.constraints].filter(Boolean);
  return {role: 'analyst', brief: ['Design an experiment to ' + variables.objective + '.',
    ...parameters, 'Specify a baseline, a first change and the decision rule.'].join('\n')};
}

export function asksAboutModel(text: string) {
  return /\b(?:what|which|whose)\s+(?:(?:ai|language|local|chat|llm|model)\s+){0,2}(?:model|llm|ai)\s+(?:is|are|do|am|does|runs?|powers?)\b|\b(?:your|active|current) (?:ai )?model\b|^\/?model[?!.]*$/i.test(text.trim());
}

// Keep credentials, private links and codes out of the transcript and local model.
// The external classifier still accepts only the canonical topic vocabulary.
export function chatSafe(text: string) {
  return text.length <= 2000 && plainText(text);
}

function plainText(text: string) {
  const compact = text.replace(/\s+/g, '');
  return Boolean(compact) && !/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/u.test(text)
    && !/[<>{}\x60\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/u.test(text)
    && !/(?:ccp[_:]|:\/\/|www\.|(?:join|recover)#|\/api\/v1\/|bearer|csrf|-----begin|api[_-]key|sk-|%2f|%5f|(?:authorization|cookie|password|secret|token|key)[:=])/i.test(compact)
    && !/[0-9a-f]{32}/i.test(compact.replaceAll('-', ''));
}

export function permitted(app: App): Plan[] {
  const workspace = activeWorkspace(app), session = app.session;
  if (!session || !['local', 'connector'].includes(session.manager ?? '') || app.locked || app.activating) return [];
  if (app.instanceScope) {
    if (workspace) return ['overview'];
    return app.view === 'workspaces' ? ['workspaces', 'guidance', 'create_workspace'] : ['workspaces', 'guidance'];
  }
  if (!workspace || session.identity.scope.workspace_id !== workspace.id) return [];
  const plans: Plan[] = ['overview', 'invitations', 'grants', 'guidance', 'shelves'];
  if (!workspace.archived && Array.isArray(session.identity.permissions)
    && hasPermission(session, workspace, 'create_shelf')) plans.push('create_shelf');
  return plans;
}

export function availableSkills(app: App, link: Link | null): Skill[] {
  if (app.session?.manager !== 'connector' || !link || !native(link.provider) || activeWorkspace(app)?.archived) return [];
  const allowed = permitted(app);
  return skills.filter(skill => allowed.includes(skill));
}

export function localPlan(words: string[], allowed: Plan[]): Plan {
  const has = (word: string) => words.includes(word);
  if (has('invitations')) return allowed.includes('invitations') ? 'invitations' : 'unknown';
  if (has('create') || has('setup')) {
    if (has('shelves') && allowed.includes('create_shelf')) return 'create_shelf';
    if (has('workspaces') && allowed.includes('create_workspace')) return 'create_workspace';
    return 'unknown';
  }
  if (has('books') || has('entries') || has('clients') || has('shelves') || has('access') || has('expiring')) {
    return allowed.includes('overview') ? 'overview' : 'unknown';
  }
  if (!words.length) return 'unknown';
  return allowed.includes('overview') ? 'overview' : allowed.includes('workspaces') ? 'workspaces' : 'unknown';
}

// Let users ask about a task without automatically opening its form. Prefer a
// fresh, authoritative read for inventory questions over model estimates.
export function localRequest(text: string, allowed: Plan[], chat: boolean): Plan | 'chat' {
  const words = preview(text);
  const plan = localPlan(words, allowed);
  if (!chat) return plan;
  if (/\b(how (do|should|can|to)|why|explain|guide me|what does)\b/i.test(text)) return 'chat';
  if (plan === 'create_workspace' || plan === 'create_shelf') return plan;
  if (plan === 'invitations' && (words.includes('open') || words.includes('pending')
    || words.includes('list') || /^invitations?\??$/i.test(text))) return plan;
  if (plan === 'overview' || plan === 'workspaces') {
    if (/\b(how many|count|summary|overview|totals?|expiring|list|stats|numbers?)\b/i.test(text)) return plan;
  }
  return 'chat';
}

export function canSignIn(app: App) {
  return app.session?.manager === 'connector' && app.session.manager_chatgpt === true
    && globalThis.location?.protocol === 'https:' && ['127.0.0.1', 'localhost'].includes(location.hostname)
    && permitted(app).length > 0;
}

// The same verified, cancellable request primitive as the mounted views.
// Also retire on effective permission changes within a session.
export function visit(app: App) {
  const key = managerKey(app), session = app.session;
  let live = true;
  const current = () => live && !app.locked && app.session === session && managerKey(app) === key;
  async function read<T>(path: string, body?: unknown): Promise<T> {
    if (!current()) throw new Error('Request retired.');
    const data = await app.read<T>(path, body, current);
    if (!current()) throw new Error('Request retired.');
    return data;
  }

  // The proof is consumed by connect only. Neither it nor the authorization
  // URL belongs in the active link, the transcript or later plan requests.
  async function login({nonce, authorize}: {nonce: string; authorize: (url: string) => Promise<string>}) {
    if (!current() || !canSignIn(app) || !isStrictUuid(nonce)) throw new Error('Sign-in disabled.');
    const scope = managerScope(app);
    const body = {provider: 'chatgpt', nonce, workspace_id: activeWorkspace(app)?.id ?? null, topics: []};
    let connected = false;
    try {
      const start = await read<{status: string; url?: string}>(endpoint, {...body, operation: 'prepare'});
      if (start?.status !== 'authorize' || typeof start.url !== 'string' || Object.keys(start).length !== 2) {
        throw new Error('Unavailable.');
      }
      const proof = await authorize(start.url);
      if (typeof proof !== 'string' || !/^[a-f0-9]{64}$/.test(proof)) throw new Error('Invalid sign-in receipt.');
      const result = await read<{status: string; first?: boolean}>(endpoint, {...body, operation: 'connect', proof});
      if (result?.status !== 'connected' || typeof result.first !== 'boolean' || Object.keys(result).length !== 2) {
        throw new Error('Unavailable.');
      }
      connected = true;
      return result.first;
    } finally {
      // Cancellation retires this visit. Only release its nonce under the same
      // identity and authority, even if the user has navigated to another view.
      const sameScope = () => !app.locked && app.session === session && managerScope(app) === scope;
      if (!connected && sameScope()) {
        void app.read(endpoint, {...body, operation: 'disconnect'}, sameScope).catch(() => {});
      }
    }
  }

  async function provider(link: Link, operation: 'prepare' | 'connect' | 'plan' | 'disconnect', question = '', effort: Effort = 'medium') {
    if (app.session?.manager !== 'connector') throw new Error('Provider access disabled.');
    if (link.provider === 'chatgpt' && (!canSignIn(app) || operation === 'prepare' || operation === 'connect')) {
      throw new Error('Browser sign-in required.');
    }
    if (!efforts.includes(effort) || (operation !== 'plan' && effort !== 'medium')) throw new Error('Invalid reasoning effort.');
    const topics = operation === 'plan' ? preview(question) : [];
    const result = await read<{pairing?: string; status?: string; plan?: Plan}>(endpoint, {
      provider: link.provider, nonce: link.nonce, workspace_id: activeWorkspace(app)?.id ?? null, operation, topics,
      // The default keeps the original request compatible with existing connectors.
      ...(effort !== 'medium' && {effort}),
    });
    if (operation === 'prepare' && result?.pairing && /^[a-f0-9]{32}$/.test(result.pairing)) return result.pairing;
    if (operation === 'connect' && result?.status === 'connected') return 'connected';
    if (operation === 'disconnect' && result?.status === 'disconnected') return 'disconnected';
    if (operation === 'plan' && result?.status === 'planned' && result.plan && Object.keys(result).length === 2) {
      const plan = result.plan;
      if (!permitted(app).includes(plan)) return 'unknown';
      // A classifier can suggest a form only for an explicit creation request.
      if (plan.startsWith('create_') && localPlan(topics, permitted(app)) !== plan) return 'unknown';
      return plan;
    }
    if (result?.status === 'denied') throw new Denied();
    throw new Error('Unavailable.');
  }

  // The only path that can send a brief to a provider. Caller review is bound
  // to the chosen link, role, effort and exact text, and is never auto-retried.
  let delegated = false;
  async function delegate(link: Link, task: Brief & {confirmed: true}, effort: Effort) {
    if (delegated || !current() || !canDelegate(app, link) || task.confirmed !== true ||
        !Object.hasOwn(taskRoles, task.role) || !efforts.includes(effort) ||
        typeof task.brief !== 'string' || briefError(task.brief)) throw new Error('Invalid task.');
    delegated = true;
    const result = await read<{status: string; answer?: string}>(endpoint, {
      provider: 'chatgpt', operation: 'delegate', nonce: link.nonce, workspace_id: activeWorkspace(app)?.id ?? null,
      topics: [], ...(effort !== 'medium' && {effort}),
      task: {role: task.role, brief: task.brief.trim(), confirmed: true},
    });
    if (result?.status === 'denied') throw new Denied();
    if (!canDelegate(app, link) || result?.status !== 'completed' || Object.keys(result).length !== 2 ||
        typeof result.answer !== 'string' || new TextEncoder().encode(result.answer).length > 6000 ||
        !plainText(result.answer)) throw new Error('Task response unavailable.');
    return result.answer.trim();
  }

  // A separate action, never a consequence of classification. No arguments,
  // topics or output can pass through the skill selector.
  async function skill(link: Link, name: Skill) {
    if (!availableSkills(app, link).includes(name)) throw new Error('Out of scope.');
    const result = await read<{status?: string}>(endpoint, {
      provider: link.provider, nonce: link.nonce, workspace_id: activeWorkspace(app)?.id ?? null,
      operation: 'skill', topics: [], skill: name,
    });
    if (result?.status === 'denied') throw new Denied();
    if ((result?.status === 'ran' || result?.status === 'disabled') && Object.keys(result).length === 1) {
      return result.status;
    }
    throw new Error('Unavailable.');
  }

  async function chat(question: string, history: ChatTurn[], preferences?: ChatPreferences) {
    if (!app.session?.manager_chat || !permitted(app).length || !chatSafe(question)) {
      throw new Error('Local chat unavailable.');
    }
    // Only send conversational turns. Never include names, credentials, page contents
    // or result cards in the conversation context.
    const recent = (preferences?.includeWorkspace === false ? [] : history.slice(-6)).map(({role, content}) => ({role, content}));
    if (recent.some(turn => !chatSafe(turn.content))) throw new Error('Private message.');
    const response = await read<{status: string; answer?: string}>(endpoint + '/chat', {
      workspace_id: activeWorkspace(app)?.id ?? null, question, history: recent,
      ...(preferences && {response_style: preferences.style, include_workspace: preferences.includeWorkspace}),
    });
    if (response?.status !== 'answered' || typeof response.answer !== 'string'
      || Object.keys(response).length !== 2 || !chatSafe(response.answer)) {
      throw new Error('Couldn’t get a local answer.');
    }
    return response.answer.trim();
  }

  async function summary(plan: Read, after: string | null = null): Promise<Summary> {
    if (!['overview', 'invitations', 'workspaces'].includes(plan) || !permitted(app).includes(plan)) throw new Error('Out of scope.');
    if (plan === 'workspaces') {
      const page = await read<{workspaces: Workspace[]; next_cursor: string | null}>('/api/v1/admin/workspaces?limit=100');
      const archived = page.workspaces.filter(item => item.archived).length;
      return {
        title: page.next_cursor ? 'First 100 workspaces' : 'Workspaces',
        details: `${page.workspaces.length - archived} active, ${archived} archived`,
        counts: [{label: 'Active', value: page.workspaces.length - archived}, {label: 'Archived', value: archived}],
      };
    }
    const workspace_id = activeWorkspace(app)!.id;
    if (plan === 'invitations') {
      const page = invitationPage(await read('/api/v1/admin/invitations/list', {workspace_id, after, limit: 16}));
      const items = (page.invitations as Invitation[]).filter(({status: s, kind}) =>
        !s.revoked && !s.expired && s.issuer_authorized && (kind !== 'initial_group' || !s.initial_closed)
        && (s.max_uses === null || s.uses < s.max_uses)).map(({kind, role, status}) => {
        if (!isStrictUuid(status.invitation_id)) throw new Error('Invalid invitation.');
        const label = kind === 'initial_group' ? 'Group' : status.target_client_id ? 'Readmission' : 'Individual';
        return {kind: label, access: role === 'read' ? 'Read only' : 'Read/write', suffix: status.invitation_id.slice(-8)};
      });
      return {title: 'Open invitations', details: `${items.length} open${after || page.next_cursor ? ' on this page' : ''}`,
        invitations: items, next: page.next_cursor};
    }
    const stats = await read<Overview>('/api/v1/admin/workspaces/overview', {workspace_id, days: 1});
    const {shelves, books, entries} = stats.totals;
    const {active_clients, credentials_expiring_within_7d: expiring, pending_invitations: pending} = stats.access;
    if (stats.workspace_id !== workspace_id || ![shelves, books, entries, active_clients, expiring, pending]
      .every(n => Number.isSafeInteger(n) && n >= 0)) throw new Error('Invalid overview.');
    return {title: 'Workspace overview', details: `${shelves} ${shelves === 1 ? 'shelf' : 'shelves'}, ${books} ${books === 1 ? 'book' : 'books'}, ${entries} ${entries === 1 ? 'entry' : 'entries'}`,
      counts: [{label: 'Shelves', value: shelves}, {label: 'Books', value: books}, {label: 'Entries', value: entries}],
      access: {active: active_clients, pending},
      warning: expiring ? `${expiring} ${expiring === 1 ? 'credential expires' : 'credentials expire'} within 7 days` : undefined};
  }

  return {current, cancel: () => { live = false; }, summary, login, provider, delegate, skill, chat};
}

export class Denied extends Error {}

export function canPropose(app: App, kind: Change): boolean {
  return (kind === 'create_shelf' || kind === 'create_workspace') && permitted(app).includes(kind)
    && !app.pending && !app.dirty && !app.workspaceCreates && !app.accessWrites
    && !app.createdWorkspace && !app.accessSecret;
}

function valid(name: string) {
  return name && new TextEncoder().encode(name).length <= 256 && !/[\p{Cc}\p{Cf}]/u.test(name);
}

export function propose(app: App, kind: Change, rawName: string, rawOwner = '') {
  const name = rawName.trim(), owner = rawOwner.trim();
  if (!canPropose(app, kind) || !valid(name) || (kind === 'create_workspace' && !valid(owner))) return null;
  const workspace = activeWorkspace(app);
  const attempt = visit(app);
  const target = workspace?.id ?? app.session!.instance_id;
  let used = false;
  return Object.freeze({
    name, owner, target, kind, cancel: attempt.cancel,
    async confirm() {
      if (used || !attempt.current()) return 'retired';
      used = true;
      await app.verify();
      if (!attempt.current() || !canPropose(app, kind)) return 'retired';
      // No operation IDs. Consume the attempt even on timeout or a malformed
      // receipt. Keep the one-time owner key exclusively in the panel flow.
      if (kind === 'create_workspace') {
        const result = await app.createWorkspace(name, owner, 'manager-workspace', {name, owner});
        if (!result || !isStrictUuid(result.workspace_id) || typeof result.owner_key !== 'string' || !result.owner_key) return 'uncertain';
      } else {
        const body = {workspace_id: target, name, description: ''};
        const result = await app.request('/api/v1/content/shelves/create', body, item => creationConfirmedText('shelf', item));
        if (!isStrictUuid(result?.id) || result.workspace_id !== target || result.name !== name) return 'uncertain';
      }
      return 'created';
    },
  });
}
