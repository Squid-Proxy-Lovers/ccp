// SPDX-License-Identifier: AGPL-3.0-or-later
import {onMount} from 'svelte';
import {reloadView} from '../../lib/viewLifecycle.js';
import type {ViewApp} from '../../lib/app.svelte';
import {endpoint, type Directory, type Board} from './model';

// Coalesce event notifications. A write that races a poll always gets a fresh snapshot.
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
    let controller: AbortController | undefined;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let connected = false;
    let lastRead = 0;

    function schedule() {
      if (!alive || document.hidden || timer !== undefined) return;
      timer = setTimeout(() => {
        timer = undefined;
        if (!alive || document.hidden || app.locked) return;
        if (app.busy || refreshing) { schedule(); return; }
        lastRead = Date.now();
        void refresh();
      }, 200);
    }

    async function connect() {
      const session = app.session;
      if (!alive || controller || document.hidden || app.locked || !session) return;
      const request = new AbortController();
      controller = request;
      try {
        const response = await fetch('/api/v1/admin/events', {
          method: 'POST', credentials: 'same-origin', cache: 'no-store', redirect: 'error',
          headers: {'Content-Type': 'application/json', 'X-CCP-CSRF': session.csrf_token},
          body: JSON.stringify({workspace_id: workspace}), signal: request.signal,
        });
        if (!response.ok || response.headers.get('content-type') !== 'text/event-stream' || !response.body) return;
        const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
        let pending = '';
        while (alive && !document.hidden && !app.locked && app.session === session) {
          const {done, value} = await reader.read();
          if (done || request.signal.aborted) break;
          const frames = (pending + value).split('\n\n');
          pending = frames.pop() ?? '';
          if (pending.length > 256) break;
          for (const frame of frames) {
            if (!frame.startsWith('data: ')) continue;
            connected = true;
            if (!['ping', 'content'].includes(JSON.parse(frame.slice(6)).kind)) schedule();
          }
        }
      } catch {
        // Unsupported servers and transient failures use the timer below.
      } finally {
        request.abort();
        if (controller === request) {
          controller = undefined;
          connected = false;
          schedule();
        }
      }
    }
    function visibility() {
      if (document.hidden) { controller?.abort(); return; }
      schedule();
      void connect();
    }
    void refresh();
    void connect();
    const interval = setInterval(() => {
      void connect();
      // A silent worker can become offline without sending a final event.
      if (!connected || Date.now() - lastRead >= 30000) schedule();
    }, 10000);
    document.addEventListener('visibilitychange', visibility);
    return () => {
      alive = false;
      controller?.abort();
      clearTimeout(timer);
      clearInterval(interval);
      document.removeEventListener('visibilitychange', visibility);
    };
  });
  return {
    get board() { return board; }, get directory() { return directory; },
    get error() { return error; }, get refreshing() { return refreshing; }, refresh,
  };
}
