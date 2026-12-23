// SPDX-License-Identifier: AGPL-3.0-or-later
// Keep line endings in the match key so the last newline is a visible edit.
function lines(text) {
  return text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
}

/** @param {string} before @param {string} after */
export function revisionDiff(before, after) {
  const a = lines(before), b = lines(after);
  let start = 0, end = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  while (end < Math.min(a.length, b.length) - start && a[a.length-1-end] === b[b.length-1-end]) end++;
  const m = a.length - start - end, n = b.length - start - end;
  const width = n + 1;
  // Bound the LCS table to 4 MiB. Larger unrelated regions are shown as a block replacement.
  const block = m > 0 && n > 0 && (m + 1) * width > 1048576;
  const table = new Uint32Array(!block && m && n ? (m + 1) * width : 0);
  if (table.length) {
    for (let i = m - 1; i >= 0; i--) {
      for (let j = n - 1; j >= 0; j--) {
        const k = i * width + j;
        table[k] = a[start+i] === b[start+j] ? table[k+width+1] + 1 : Math.max(table[k+width], table[k+1]);
      }
    }
  }
  /** @type {{sign:string, old:number|null, next:number|null, text:string}[]} */
  const rows = [];
  let added = 0, removed = 0, omitted = 0;
  function add(sign, old, next, raw) {
    if (sign === '+') added++;
    if (sign === '-') removed++;
    if (rows.length >= 500) { omitted++; return; }
    const text = raw.endsWith('\r\n') ? raw.slice(0, -2) + ' ␍' :
      raw.endsWith('\n') ? raw.slice(0, -1) : raw + ' ⟨no newline⟩';
    rows.push({sign, old, next, text});
  }
  if (m || n) {
    for (let k = Math.max(0, start - 3); k < start; k++) add(' ', k+1, k+1, a[k]);
    let i = 0, j = 0;
    while (i < m || j < n) {
      const x = start + i, y = start + j, k = i * width + j;
      if (!block && i < m && j < n && a[x] === b[y]) {
        add(' ', x+1, y+1, a[x]); i++; j++;
      } else if (i < m && (block || j === n || table[k+width] >= table[k+1])) {
        add('-', x+1, null, a[x]); i++;
      } else {
        add('+', null, y+1, b[y]); j++;
      }
    }
    for (let k = 0; k < Math.min(end, 3); k++) add(' ', start+m+k+1, start+n+k+1, a[start+m+k]);
  }
  return {rows, added, removed, omitted, block};
}
