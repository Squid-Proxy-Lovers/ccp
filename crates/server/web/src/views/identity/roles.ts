// SPDX-License-Identifier: AGPL-3.0-or-later

type Mode = 'any' | 'all';
export interface Condition<T = string[]> {mode: Mode; require: T; block: T}
export interface Policy<T = string[]> {
  login: Condition<T>;
  instance: Condition<T>;
  rules: {condition: Condition<T>; actions: string[]}[];
  minutes: number;
}
export interface Settings {revision: string | null; policy: Policy}

export function draftCondition(condition?: Condition): Condition<string> {
  return {mode: condition?.mode ?? 'any', require: condition?.require.join(', ') ?? '', block: condition?.block.join(', ') ?? ''};
}

export function edit(policy: Policy): Policy<string> {
  return {
    login: draftCondition(policy.login), instance: draftCondition(policy.instance), minutes: policy.minutes,
    rules: policy.rules.map(({condition, actions}) => ({condition: draftCondition(condition), actions: [...actions]})),
  };
}

// Snowflakes exceed JS safe integer precision. Keep their original digits all the way to the server.
export function roleIds(text: string) {
  return text.split(/[,\s]+/).filter(Boolean).map(id => id.replace(/^<@&([0-9]+)>$/, '$1'));
}

function parse(condition: Condition<string>): Condition {
  return {mode: condition.mode, require: roleIds(condition.require), block: roleIds(condition.block)};
}

export function serialize(draft: Policy<string>): Policy {
  return {
    login: parse(draft.login), instance: parse(draft.instance), minutes: draft.minutes,
    rules: draft.rules.map(({actions, condition}) => ({actions, condition: parse(condition)})),
  };
}

export function roleError(ids: string[], guild: string) {
  if (ids.some(id => !/^[1-9][0-9]{0,19}$/.test(id) || BigInt(id) > 18446744073709551615n)) return 'Use numeric Discord role IDs.';
  if (ids.includes(guild)) return 'Use a role ID. The server ID represents @everyone.';
  if (new Set(ids).size !== ids.length) return 'Use each role only once per condition.';
  return '';
}

export function validate(policy: Policy, guild: string): string {
  const conditions: [string, Condition][] = [['Sign-in', policy.login], ['Instance admins', policy.instance],
    ...policy.rules.map(({condition}, i): [string, Condition] => ['Rule ' + (i + 1), condition])];
  for (const [name, item] of conditions) {
    const ids = [...item.require, ...item.block];
    const error = ids.length > 64 ? 'Choose up to 64 roles.' : roleError(ids, guild);
    if (error) return error + ' (' + name + ')';
  }
  for (const [index, {condition, actions}] of policy.rules.entries()) {
    if (!actions.length || !(condition.require.length || condition.block.length)) {
      return 'Choose at least one action and one role for rule ' + (index + 1) + '.';
    }
  }
  return '';
}

function matches(item: Condition, roles: string[]) {
  return !item.block.some(id => roles.includes(id)) && (!item.require.length ||
    (item.mode === 'all' ? item.require.every(id => roles.includes(id)) : item.require.some(id => roles.includes(id))));
}

export function preview(policy: Policy, ids: string[]) {
  const login = matches(policy.login, ids);
  const denied = policy.rules.filter(rule => !matches(rule.condition, ids)).flatMap(rule => rule.actions);
  return {login, instance: login && matches(policy.instance, ids), denied: [...new Set(denied)]};
}
