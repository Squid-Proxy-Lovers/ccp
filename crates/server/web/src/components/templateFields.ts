// SPDX-License-Identifier: AGPL-3.0-or-later
import type {PixelIcon} from './PixelArt.svelte';

export type Field = {key: string; label: string; hint: string; required?: boolean};
export type Starter = {name: string; label: string; icon: PixelIcon; description: string; fields: Field[]};
type Book = {name: string; description: string; seed_entries: {name: string; description?: string; text: string; labels: string[]}[]};
export type Shelf = {name: string; description: string; books: Book[]};

// Setup and Manager share the same questions. The server renders the same plans as the CLI.
export const starters: Starter[] = [
  {name: 'empty', label: 'Blank workspace', icon: 'squid', description: 'Organize your own shelves and books.', fields: []},
  {name: 'code-review', label: 'Code review', icon: 'search', description: 'Check changes and verify findings.',
    fields: [{key: 'scope', label: 'What are you reviewing?', hint: 'Current changes'}]},
  {name: 'research-handoff', label: 'Research handoff', icon: 'book', description: 'Collect evidence and open questions.',
    fields: [{key: 'topic', label: 'Research topic', hint: 'Investigation'}]},
  {name: 'hill-climbing', label: 'Hill climbing', icon: 'peaks', description: 'Compare experiments against a baseline.',
    fields: [
      {key: 'objective', label: 'What do you want to improve?', hint: 'Reduce build time', required: true},
      {key: 'eval_command', label: 'Evaluation command', hint: 'e.g. time make build'},
      {key: 'runs', label: 'Runs per experiment', hint: '3'},
      {key: 'noise_floor', label: 'Baseline variability', hint: 'e.g. 2%'},
      {key: 'constraints', label: 'Constraints', hint: 'Keep the test data fixed'},
    ]},
];

export function templateSelection(item: Starter, values: Record<string, string>) {
  const variables: Record<string, string> = {};
  for (const {key} of item.fields) {
    const value = values[key]?.trim();
    if (value) variables[key] = value;
  }
  return {name: item.name, variables};
}

// Match only named layouts or an explicit review target. An ambiguous brief
// opens the chooser. All suggestions remain editable before the first request.
const names: Record<string, RegExp> = {
  'code-review': /\b(?:code[ _-]+reviews?|(?:set[ -]?up|start|create|make|new|template for)\s+(?:a\s+)?review(?=\s+(?:(?:of|for)\s+)?(?:PR\b|pull request\b|#\d)))\b/i,
  'research-handoff': /\b(?:research[ _-]+hand[ _-]?offs?|hand[ -]?off research)\b/i,
  'hill-climbing': /\bhill[ _-]?climb(?:ing)?\b/i,
};

export function detectTemplate(text: string) {
  return /\btemplates?\b/i.test(text) || Object.values(names).some(name => name.test(text));
}

export function suggestTemplate(text: string) {
  const matches = starters.filter(item => names[item.name]?.test(text));
  return matches.length === 1 ? matches[0] : undefined;
}

export function templateFields(item: Starter, text: string): Record<string, string> {
  const values = Object.fromEntries(item.fields.map(({key}) => [key, '']));
  const name = names[item.name]?.exec(text);
  const brief = name ? text.slice(name.index + name[0].length) : text;

  // A quoted assignment can include commas, spaces and other assignments.
  // Unquoted values extend to the next key. Unknown keys never become fields.
  const assignment = /(?:^|[\s,;])(?:(?:and|with)\s+)?(?:a\s+)?(?:(scope|topic|objective|eval(?:uation)?[ _-]command|runs|noise[ _-]floor|constraints)\s*[:=]|(noise floor)\s+of\s+|([a-z][\w-]*)\s*=)\s*(?:"([^"]*)"|'([^']*)')?/gi;
  const keys = [...brief.matchAll(assignment)];
  for (const [i, match] of keys.entries()) {
    const key = (match[1] ?? match[2] ?? match[3]!).toLowerCase().replace('evaluation', 'eval').replace(/[ -]/g, '_');
    if (!Object.hasOwn(values, key)) continue;
    const rest = brief.slice(match.index + match[0].length, keys[i + 1]?.index);
    values[key] = (match[4] ?? match[5] ?? rest.trim().replace(/[,;]$/, '')).trim();
  }
  const first = item.fields[0];
  if (!name || !first || values[first.key]) return values;
  let target = brief.slice(0, keys[0]?.index).trim()
    .replace(/^(?:workspace\s+)?template\b/i, '').trim()
    .replace(/^[:,-]\s*/, '').replace(/^(?:for|of|on|about|to|with|called|named)\b\s*/i, '')
    .replace(/[.,;!?]+$/, '').trim();
  if (item.name === 'hill-climbing') {
    target = target.replace(/(?:^|[,\s]+)(?:(?:with|over|for|across|using)\s+)?(\d+)\s+runs?(?: per experiment)?$/i,
      (_, runs) => { values.runs ||= runs; return ''; });
  }
  values[first.key] = target.replace(/^(['"])(.*)\1$/, '$2').trim();
  return values;
}
