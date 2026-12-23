// SPDX-License-Identifier: AGPL-3.0-or-later
import {onMount} from 'svelte';
import {reloadView} from '../../lib/viewLifecycle.js';
import type {ViewApp} from '../../lib/app.svelte';
import {endpoint, type Directory, type Board} from './model';

// Coalesce periodic reads. A write that races a poll always gets a fresh snapshot.
export function live(app: ViewApp, workspace: string) {
  let board = $state.raw<Board | null>(null);
  let directory = $state.raw<Directory | null>(null);
  let refreshing = $state(false);
  let error = $state('');
  let visit = 0;
  let alive = true;
  async function refresh() {
    if (!alive || app.locked || document.hidden) return;
    const id = ++visit;
    const current = () => alive && id === visit;
    refreshing = true;
    const read = <T>(action: string) => app.read<T>(endpoint, {workspace_id: workspace, command: {action}}, current);
    const [tasks, agents] = await Promise.allSettled([read<Board>('board'), read<Directory>('list')]);
    if (!current()) return;
    refreshing = false;
    if (tasks.status === 'fulfilled') board = tasks.value;
    if (agents.status === 'fulfilled') directory = agents.value;
    error = tasks.status !== 'fulfilled' || agents.status !== 'fulfilled'
      ? 'Some updates are unavailable. Showing the last successful results.' : '';
  }
  reloadView(app, refresh);
  onMount(() => {
    const update = () => { if (!app.busy && !refreshing) void refresh(); };
    void refresh();
    const timer = setInterval(update, 10000);
    document.addEventListener('visibilitychange', update);
    return () => { alive = false; clearInterval(timer); document.removeEventListener('visibilitychange', update); };
  });
  return {
    get board() { return board; }, get directory() { return directory; },
    get error() { return error; }, get refreshing() { return refreshing; }, refresh,
  };
}
