// SPDX-License-Identifier: AGPL-3.0-or-later
// Views that belong to the instance rather than the open workspace. They
// render without a workspace and never re-inspect one on entry.
export const INSTANCE_VIEWS = Object.freeze(['workspaces', 'global-guidance', 'updates']);

/** @param {string} view */
export const isInstanceView = view => INSTANCE_VIEWS.includes(view);
