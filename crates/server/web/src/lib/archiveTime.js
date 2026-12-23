// SPDX-License-Identifier: AGPL-3.0-or-later
// HTML datetime-local uses the operator's clock. Keep the server comparison
// in epoch seconds, including when the chosen time spans a DST transition.
/** @param {number} seconds */
export function localTime(seconds) {
  const date = new Date(seconds * 1000);
  return new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 19);
}

/** @param {string} input */
export function archiveTime(input, now = Date.now()) {
  if (!input) return null;
  const seconds = new Date(input).getTime() / 1000;
  if (!Number.isSafeInteger(seconds) || seconds <= now / 1000 || seconds > 253402300799 ||
      localTime(seconds) !== (input.length === 16 ? input + ':00' : input)) {
    throw new Error('Choose a valid future archive time in your local time zone.');
  }
  return seconds;
}
