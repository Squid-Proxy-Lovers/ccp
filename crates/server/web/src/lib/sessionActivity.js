// SPDX-License-Identifier: AGPL-3.0-or-later
// Deliberate input only. Focus, navigation, scroll events caused by layout,
// polling and synthetic DOM events never generate an activity report.
const inputs = ['pointerdown', 'keydown', 'input', 'click', 'wheel'];
const interval = 30_000;

export function watchActivity(target, doc, renew, clock = globalThis) {
  let next = 0;
  let last = 0;
  let timer;
  let inFlight = false;
  let disposed = false;

  async function send() {
    timer = undefined;
    const now = clock.Date.now();
    // A suspended page may wake hours after the last input.
    if (disposed || doc.hidden || now < last || now - last > interval) return;
    if (inFlight) return;
    next = now + interval;
    inFlight = true;
    try { await renew(); }
    finally { inFlight = false; }
  }
  function interact(event) {
    if (disposed || doc.hidden || !event.isTrusted || event.repeat) return;
    const now = clock.Date.now();
    if (now >= next || next - now > interval) {
      clock.clearTimeout(timer);
      last = now;
      void send();
    } else if (now - (next - interval) >= 1000) {
      // Coalesce continuous typing and wheel events, including the final edit.
      last = now;
      timer ??= clock.setTimeout(send, next - now);
    }
  }
  function discard() {
    clock.clearTimeout(timer);
    timer = undefined;
    next = 0;
  }
  function visibility() {
    if (doc.hidden) discard();
  }
  for (const name of inputs) target.addEventListener(name, interact, {capture:true, passive:true});
  doc.addEventListener('visibilitychange', visibility);
  target.addEventListener('pagehide', discard);
  return () => {
    disposed = true;
    discard();
    for (const name of inputs) target.removeEventListener(name, interact, true);
    doc.removeEventListener('visibilitychange', visibility);
    target.removeEventListener('pagehide', discard);
  };
}
