// SPDX-License-Identifier: AGPL-3.0-or-later
// The locked-screen discard decision, including the asynchronous confirmation.
export function lockedSignInBlocked(state) {
  return state.workspaceCreates > 0 || state.accessWrites > 0;
}

function discardSnapshot(state) {
  // Compare the workspace ID, never the raw owner key. New creates have new
  // IDs. A session replacement also invalidates an open discard decision.
  return {
    recovery: state.recoveryText(),
    ownerWorkspaceId: state.createdWorkspace?.workspace_id ?? null,
    accessSecret: state.accessSecret,
    deletion: state.deletion,
    pending: state.pending,
    session: state.session,
  };
}

export async function discardAndSignIn(state, confirmAction, reset) {
  if (lockedSignInBlocked(state)) return;
  const snapshot = discardSnapshot(state);
  const recovery = snapshot.recovery;
  const accessSecret = Boolean(snapshot.accessSecret);
  const accessLabel = snapshot.accessSecret?.kind === 'enrollment_link' ? 'enrollment link' : 'one-time access secret';
  const ownerKey = snapshot.ownerWorkspaceId !== null;
  if (!recovery && !ownerKey && !accessSecret && !state.deletion) { reset(); return; }
  const deletionOnly = Boolean(state.deletion && (!state.pending || state.pending === state.deletion.reference)) && !recovery && !ownerKey && !accessSecret;
  const ok = await confirmAction(deletionOnly
    ? {title: 'Return to sign in?', body: 'Deletion tracking stays on this page. Signing in won’t cancel the request.', confirm: 'Return to sign in'}
    : {
      title: 'Discard local work?',
      body: `Copy anything you need before continuing.${ownerKey ? ' This also discards the workspace owner key shown below.' : ''}${accessSecret ? ` This also discards the ${accessLabel} shown below.` : ''}${snapshot.pending ? ' Discarding local work won’t cancel a request already sent to the server.' : ''}`,
      confirm: 'Discard and sign in', destructive: true,
    });
  if (!ok || lockedSignInBlocked(state)) return;
  const current = discardSnapshot(state);
  // Refuse an outdated approval; another click opens a fresh decision that
  // describes the current work. No secret is cleared by the old approval.
  if (Object.keys(snapshot).some(key => snapshot[key] !== current[key])) return;
  reset();
}
