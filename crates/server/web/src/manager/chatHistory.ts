// SPDX-License-Identifier: AGPL-3.0-or-later
import type {App} from '../lib/app.svelte';
import {isStrictUuid} from '../lib/model.js';
import type {AppliedTemplate, ChatTurn, Summary, TaskRole} from './manager';

export const clearedContext = 'Local context cleared.';
export type ChatMeta = {id: string; title: string; updated_at: number; revision: number; count: number};
export type TopicTurn = {role: 'user'; topics: string[]; provider: string; action?: string};
export type Turn = (ChatTurn & {local?: boolean}) | {role: 'user'; brief: string; specialist: TaskRole}
  | {role: 'assistant'; content: string; specialist: TaskRole}
  | {role: 'assistant'; applied: AppliedTemplate} | TopicTurn | {role: 'assistant'; summary: Summary}
  | {role: 'assistant'; snapshot: string};
type Role = TaskRole | 'user' | 'assistant' | 'action' | 'result' | 'local_user' | 'local_assistant';
export type SavedMessage = {role: Role; content: string};
type SavedChat = ChatMeta & {messages: SavedMessage[]};
const path = '/api/v1/admin/manager/history';
const encoder = new TextEncoder();
const bytes = (text: string) => encoder.encode(text).length;

export function chatTitle(text: string) {
  const line = text.trim().split('\n', 1)[0]?.replace(/\s+/g, ' ').replace(/^[#*\s]+/, '') || 'Conversation';
  let title = '';
  for (const char of line) {
    if (title.length >= 62 || bytes(title + char) > 150) return title.trimEnd() + '…';
    title += char;
  }
  return title;
}

// Save a display-only snapshot. A saved conversation is never a source of
// actions, approval receipts, invitation identifiers or model instructions.
export function snapshotTurn(turn: Turn): SavedMessage {
  if ('topics' in turn) return {role: 'action', content: turn.action ?? turn.topics.join(', ')};
  if ('brief' in turn) return {role: 'user', content: turn.brief};
  if ('applied' in turn) {
    const label = turn.applied.name === 'code-review' ? 'Code review'
      : turn.applied.name === 'research-handoff' ? 'Research handoff' : 'Hill climbing';
    return {role:'result', content:label + ' template applied'};
  }
  if ('snapshot' in turn) return {role: 'result', content: turn.snapshot};
  if ('summary' in turn) {
    const {title, details, access, warning, invitations} = turn.summary;
    const lines = [title, details];
    if (access) lines.push('Active clients: ' + access.active, 'Pending invitations: ' + access.pending);
    if (warning) lines.push(warning);
    for (const row of invitations ?? []) lines.push(row.kind + ' (' + row.access + ')');
    return {role:'result', content:lines.join('\n')};
  }
  if ('specialist' in turn) return {role: turn.specialist, content: turn.content};
  const role = turn.local ? turn.role === 'user' ? 'local_user' : 'local_assistant' : turn.role;
  return {role, content:turn.content};
}

function restore({role, content}: SavedMessage): Turn {
  if (typeof content !== 'string' || !content.trim() || bytes(content) > 8192) throw new Error('Invalid message.');
  switch (role) {
    case 'action': case 'user': return {role:'user', content};
    case 'result': return {role:'assistant', snapshot:content};
    case 'assistant': return {role, content};
    case 'local_user': return {role:'user', content, local:true};
    case 'local_assistant': return {role:'assistant', content, local:true};
    case 'planner': case 'reviewer': case 'researcher': case 'analyst':
      return {role:'assistant', content, specialist:role};
    default: throw new Error('Unknown message type.');
  }
}

function metadata(value: ChatMeta, id = value?.id) {
  if (!isStrictUuid(id) || value?.id !== id || !Number.isSafeInteger(value.updated_at) || !Number.isFinite(new Date(value.updated_at * 1000).getTime())
    || !Number.isSafeInteger(value.revision) || value.revision < 1 || typeof value.title !== 'string'
    || !value.title.trim() || bytes(value.title) > 160 || !Number.isSafeInteger(value.count)
    || value.count < 1 || value.count > 200) throw new Error('Invalid conversation.');
  const {title, updated_at, revision, count} = value;
  return {id, title, updated_at, revision, count};
}

export function chatArchive(app: Pick<App,'read' | 'request'>, workspace_id: string | null, current: () => boolean) {
  function check() {
    if (!current()) throw new Error('The account or workspace changed.');
  }

  // Serialize each append even if the next reply arrives before its question
  // has been acknowledged. Closing the drawer doesn't discard queued writes.
  let pending = Promise.resolve();
  function writer(existing: ChatMeta | null, failed: (message: string) => void) {
    const id = existing?.id ?? crypto.randomUUID();
    let revision = existing?.revision ?? 0;
    let count = existing?.count ?? 0;
    let blocked = false;
    function record(turn: Turn) {
      const entry = snapshotTurn(turn);
      pending = pending.then(async () => {
        if (blocked || !current()) return;
        const receipt = await app.request<ChatMeta>(path, {
          operation:'append', workspace_id, id, expected_revision:revision, messages:[entry],
          ...(!revision && {title:chatTitle(entry.content)}),
        });
        const updated = metadata(receipt, id);
        if (updated.revision !== revision + 1 || updated.count !== count + 1) throw new Error('Unexpected revision.');
        revision = updated.revision;
        count = updated.count;
      }).catch(error => {
        blocked = true;
        if (!current()) return;
        failed(error?.status === 409 ? 'Chat changed in another tab. Open the latest copy in history.'
          : error?.status === 413 ? 'History is full. Delete an old chat or start a new one.'
          : 'Couldn’t confirm the save. New messages will stay in this tab.');
      });
    }
    return {id, record, get revision() { return revision; }};
  }
  async function list(query: string) {
    await pending;
    check();
    const {chats} = await app.read<{chats: ChatMeta[]}>(path,
      {operation:'list', workspace_id, ...(query.trim() && {query:query.trim()})}, current);
    check();
    if (!Array.isArray(chats) || chats.length > 100) throw new Error('Couldn’t load conversations.');
    return chats.map(item => metadata(item));
  }
  async function get(id: string) {
    await pending;
    check();
    const chat = await app.read<SavedChat>(path, {operation:'get', workspace_id, id}, current);
    check();
    const meta = metadata(chat, id);
    if (!Array.isArray(chat.messages) || chat.messages.length !== meta.count) throw new Error('Incomplete conversation.');
    const turns = chat.messages.map(restore);
    // Only consented on-host chat pairs can re-enter the local model window.
    const context: ChatTurn[] = [];
    for (let i = 1; i < chat.messages.length; i++) {
      const question = chat.messages[i - 1]!, reply = chat.messages[i]!;
      if (reply.role === 'result' && reply.content === clearedContext) context.length = 0;
      if (question.role === 'local_user' && reply.role === 'local_assistant') {
        context.push({role:'user', content:question.content}, {role:'assistant', content:reply.content});
      }
    }
    return {meta, turns, context:context.slice(-6)};
  }
  async function rename(chat: ChatMeta, title: string) {
    await pending;
    check();
    const updated = await app.request<ChatMeta>(path, {
      operation:'rename', workspace_id, id:chat.id, expected_revision:chat.revision, title:title.trim(),
    });
    check();
    return metadata(updated, chat.id);
  }
  async function remove(chat: ChatMeta) {
    await pending;
    check();
    const ack = await app.request<{id:string; deleted:boolean}>(path, {
      operation:'delete', workspace_id, id:chat.id, expected_revision:chat.revision,
    });
    check();
    if (ack.id !== chat.id || ack.deleted !== true) throw new Error('Couldn’t confirm deletion.');
  }
  return {writer, list, get, rename, remove};
}
