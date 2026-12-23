// SPDX-License-Identifier: AGPL-3.0-or-later
// Keep operator-defined labels intact. Shorten only CCP-generated client names.
export function clientLabel(name: string, id: string | null) {
  return id && name === 'client-' + id.replaceAll('-', '') ? 'Client ' + id.slice(0, 8) : name;
}
