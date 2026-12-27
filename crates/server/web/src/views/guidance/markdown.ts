// SPDX-License-Identifier: AGPL-3.0-or-later
import {Lexer, type MarkedToken, type Token} from 'marked';

// No extensions are registered, so every token belongs to the built-in union.
export const builtins = (tokens: Token[]) => tokens as MarkedToken[];

export function markdownTokens(source: string): MarkedToken[] | null {
  try {
    return builtins(Lexer.lex(source, {gfm: true}));
  } catch {
    // A malformed or deeply nested draft must remain editable.
    return null;
  }
}

export function webLink(href: string): string | null {
  try {
    const url = new URL(href);
    return url.protocol === 'https:' || url.protocol === 'http:' ? url.href : null;
  } catch {
    return null;
  }
}
