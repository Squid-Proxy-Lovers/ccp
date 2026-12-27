// SPDX-License-Identifier: AGPL-3.0-or-later
// Creation-form draft storage: plain operations on the `drafts` record kept by
// app.svelte.ts (`Record<string, Record<string, string>>`), kept here so they
// stay testable without the rune compiler. Dropping a key must leave any other
// caller holding the old field object orphaned; re-acquire after a drop to get
// the live one back (see views/Workspaces.svelte and context/CreateNodeForm.svelte).

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** A readable name for a form-draft key such as `context.book.<uuid>.<uuid>`: "Context book draft". */
export function draftLabel(key) {
  const words = key.split(/[.:/]/).filter(part => part && !UUID.test(part)).join(' ').replace(/[-_]+/g, ' ');
  return `${words.charAt(0).toUpperCase()}${words.slice(1)} draft`;
}

/** Returns the live field object for `key`, creating an empty one if needed. */
export function acquireDraft(drafts, key) {
  drafts[key] ??= {};
  return drafts[key];
}

/** Reads `key` without creating it; use where acquiring would pollute `drafts` (e.g. a list render). */
export function peekDraft(drafts, key) {
  return drafts[key] ?? {};
}

/** Removes `key`. Any object a caller already holds for it becomes orphaned. */
export function dropDraft(drafts, key) {
  delete drafts[key];
}

/**
 * Removes `key` only if its current value is still `expected` (by identity).
 * Use after an async write: a draft typed into a fresh form while the write
 * was in flight must never be erased by that write's own completion.
 * Returns whether it actually dropped anything.
 */
export function dropDraftIfCurrent(drafts, key, expected) {
  if (drafts[key] !== expected) return false;
  delete drafts[key];
  return true;
}

/** True if `expected` is still the live draft object for `key`. */
export function isCurrentDraft(drafts, key, expected) {
  return drafts[key] === expected;
}

export function hasDraftContent(fields) {
  return Object.values(fields).some(value => value.trim() !== '');
}

export function hasAnyDraftContent(drafts) {
  return Object.values(drafts).some(hasDraftContent);
}

/** Readable labels for every draft that currently has content, e.g. for
 * naming what a discard decision would discard without dumping full text. */
export function draftLabels(drafts) {
  return Object.entries(drafts).filter(([, fields]) => hasDraftContent(fields))
    .map(([key, fields]) => key.startsWith('saved:') && fields.label ? fields.label : draftLabel(key));
}

/** A shelf row's badge: "New" wins over a kept book draft under it; neither
 * mutates anything, so the caller must pass an already-peeked draft. */
export function shelfBadgeLabel(isNew, bookDraftFields) {
  if (isNew) return 'New';
  return hasDraftContent(bookDraftFields) ? 'Book draft kept' : undefined;
}

/** Present editor text for review without changing the original used for restoration. */
export function draftPreview(text) {
  let draft;
  try { draft = JSON.parse(text); } catch { return text; }
  if (!draft || !Object.hasOwn(draft, 'base_revision')) return text;
  if (draft.scope && typeof draft.text === 'string') return draft.text || 'Guidance cleared';
  if (!draft.book_id) return text;
  const {entry, append_note} = draft;
  const parts = [];
  if (entry) {
    if (entry.name) parts.push(entry.name);
    if (entry.description) parts.push(entry.description);
    if (entry.labels) parts.push(`Labels: ${entry.labels}`);
    if (entry.text) parts.push(entry.text);
  }
  if (append_note) parts.push(`Note: ${append_note}`);
  return parts.length ? parts.join('\n\n') : text;
}

/** One recovery block per non-empty draft: its label, then `field: value` lines. */
export function draftsRecoveryParts(drafts, preview = false) {
  const parts = [];
  for (const [key, fields] of Object.entries(drafts)) {
    if (key.startsWith('context-recovery:') || key.startsWith('saved:')) {
      if (fields.text?.trim()) parts.push([fields.label || draftLabel(key), preview ? draftPreview(fields.text) : fields.text].join('\n'));
      continue;
    }
    const filled = Object.entries(fields).filter(([, value]) => value.trim());
    if (filled.length) parts.push([draftLabel(key), ...filled.map(([name, value]) => `${name}: ${value}`)].join('\n'));
  }
  return parts;
}

/** Unsent edits only. A request that may have reached the server always needs its exact body. */
export function draftReview(draft, drafts) {
  return [draftPreview(draft), ...draftsRecoveryParts(drafts, true)].filter(Boolean).join('\n\n');
}

/** Unsaved local work as plain text: the pending or edited body, then each form draft by name. */
export function recoveryText(pending, draft, drafts) {
  const parts = [];
  if (pending) parts.push(pending.body);
  else if (draft) parts.push(draft);
  parts.push(...draftsRecoveryParts(drafts));
  return parts.join('\n\n');
}
