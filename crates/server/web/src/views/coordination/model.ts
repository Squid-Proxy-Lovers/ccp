// SPDX-License-Identifier: AGPL-3.0-or-later
export type Presence = 'online' | 'working' | 'idle' | 'offline';
export type Agent = {name: string; state: Presence; task: string | null; last_seen: number | null; pending: number};
export type Directory = {observed_at: number; agents: Agent[]; offline_after: number};
export type Group = {id: string; name: string; members: string[]; revision: number};
export type Capability = {agent: string; model: string; repo: string; tools: string[]; skills: string[]};
export const states = ['backlog', 'assigned', 'working', 'blocked', 'completed'] as const;
export type Stage = typeof states[number];
export type Task = {
  lease_until?: number; recoveries?: number;
  id: string; title: string; details: string; state: Stage; assignee: string | null; creator: string;
  group_id: string | null; group_name: string | null; assigned_by: string | null; updated_by: string; dependencies: string[]; handoff: string; outcome: string; revision: number; updated_at: number;
};
export type Board = {
  result: 'board'; observed_at: number; truncated: boolean; tasks: Task[]; groups: Group[]; capabilities: Capability[];
  reservations: {agent: string; repo: string; path: string; expires_at: number}[];
  events: {at: number; actor: string; kind: string; summary: string}[];
  usage: {agent: string; model: string; input_tokens: number; output_tokens: number; cost_micros: number}[];
};
export type Changed = {result: 'changed'; id: string};
export const endpoint = '/api/v1/admin/agents';
export const stages: Record<Stage, {label: string; color: string}> = {
  backlog: {label: 'Backlog', color: 'bg-muted-foreground/50'},
  assigned: {label: 'Assigned', color: 'bg-violet-500'},
  working: {label: 'Working', color: 'bg-blue-500'},
  blocked: {label: 'Blocked', color: 'bg-amber-500'},
  completed: {label: 'Completed', color: 'bg-emerald-500'},
};
export const byteSize = (value: string) => new TextEncoder().encode(value).length;
export const dollars = new Intl.NumberFormat('en-US', {style: 'currency', currency: 'USD', maximumFractionDigits: 6});
export const whole = new Intl.NumberFormat();
export function actor(value: string) {
  if (value === '@recovery') return 'Automatic recovery';
  return value.startsWith('@admin:') ? 'Administrator · ' + value.slice(7, 15) : value;
}

// Match on the local form. A suggestion is never sent until explicitly selected.
export function suggest(text: string, directory: Directory, board: Board) {
  const words = new Set(text.toLowerCase().match(/[\p{L}\p{N}#+]+/gu));
  const capabilities = new Map(board.capabilities.map(cap => [cap.agent, cap]));
  return directory.agents.filter(agent => agent.state !== 'offline').map(agent => {
    const cap = capabilities.get(agent.name);
    const labels = cap ? [...cap.skills, ...cap.tools, cap.model, cap.repo] : [];
    const matches = [...new Set(labels.filter(label => {
      const tokens = label.toLowerCase().match(/[\p{L}\p{N}#+]+/gu);
      return tokens?.some(word => word.length > 1 && words.has(word));
    }))];
    const open = board.tasks.filter(task => task.assignee === agent.name && task.state !== 'completed').length;
    const load = open + agent.pending + (agent.state === 'working' ? 2 : 0);
    return {agent, matches, open, load};
  }).sort((a, b) => b.matches.length - a.matches.length || a.load - b.load || a.agent.name.localeCompare(b.agent.name))[0];
}

export type Recipient = {kind: 'direct'; name: string} | {kind: 'broadcast'; group?: Group};
