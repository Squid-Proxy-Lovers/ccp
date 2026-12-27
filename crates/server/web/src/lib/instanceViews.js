// SPDX-License-Identifier: AGPL-3.0-or-later
// Views that belong to the instance rather than the open workspace. They
// render without a workspace and never re-inspect one on entry.
export const INSTANCE_VIEWS = Object.freeze(['workspaces', 'global-guidance', 'updates', 'server']);

// The account page also works without a workspace for either key scope.
/** @param {string} view */
export const isInstanceView = view => view === 'identity' || INSTANCE_VIEWS.includes(view);
