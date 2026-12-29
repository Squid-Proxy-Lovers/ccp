// SPDX-License-Identifier: AGPL-3.0-or-later
// Only an opaque, single-use completion receipt returns to the panel. The
// authorization code, verifier and provider credentials stay with the connector.
export class LoginError extends Error {}

const prefix = '#manager-return=';
const channel = (id: string) => new BroadcastChannel('ccp-manager-login-' + id);

export function finishLogin(target: HTMLElement): boolean {
  if (location.pathname !== '/admin/' || !location.hash.startsWith(prefix)) return false;
  const result = location.hash.slice(prefix.length);
  history.replaceState(null, '', '/admin/');
  const match = /^([0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12})\.([0-9a-f]{64}|cancel)$/.exec(result);
  target.textContent = 'Return to CCP Manager. You can close this tab.';
  if (match?.[1] && match[2] && typeof BroadcastChannel !== 'undefined') {
    const relay = channel(match[1]);
    relay.postMessage(match[2]);
    relay.close();
    window.close();
  }
  return true;
}

function verifiedUrl(value: string) {
  const url = new URL(value);
  const redirects = url.searchParams.getAll('redirect_uri');
  if (url.origin !== 'https://auth.openai.com' || url.pathname !== '/api/accounts/authorize'
      || url.username || url.password || url.hash || redirects.length !== 1
      || !/^http:\/\/127\.0\.0\.1:[1-9][0-9]{0,4}\/auth\/callback$/.test(redirects[0] ?? '')) {
    throw new Error('Unexpected ChatGPT sign-in URL.');
  }
  return url.href;
}

// Open synchronously during the click. A provider may isolate its window
// using COOP, so a lost opener is not a reliable cancellation signal.
export function beginLogin() {
  const nonce = crypto.randomUUID();
  const relay = channel(nonce);
  const popup = window.open('about:blank', '_blank');
  if (!popup) {
    relay.close();
    throw new LoginError('Allow pop-ups for CCP to sign in with ChatGPT.');
  }
  popup.opener = null;
  popup.document.title = 'Sign in with ChatGPT';
  popup.document.body.textContent = 'Opening ChatGPT…';
  let rejectPending: ((reason: Error) => void) | undefined;
  let timer: number | undefined;
  let closed = false;
  let navigating = false;

  function close() {
    if (closed) return;
    closed = true;
    clearTimeout(timer);
    relay.close();
    // Closing an isolated cross-origin window can put the provider URL
    // in the browser console. The return document closes itself instead.
    if (!navigating && !popup?.closed) popup?.close();
    rejectPending?.(new LoginError('Sign-in cancelled.'));
    rejectPending = undefined;
  }

  return {
    nonce, close,
    async authorize(url: string): Promise<string> {
      try {
        if (closed || popup.closed) throw new LoginError('Sign-in cancelled.');
        const destination = verifiedUrl(url);
        return await new Promise<string>((resolve, reject) => {
          rejectPending = reject;
          relay.onmessage = ({data}) => {
            if (typeof data !== 'string') return;
            if (data === 'cancel') reject(new LoginError('Sign-in cancelled.'));
            else if (/^[0-9a-f]{64}$/.test(data)) resolve(data);
          };
          timer = window.setTimeout(() => reject(new LoginError('ChatGPT sign-in expired.')), 600000);
          popup.location.replace(destination);
          navigating = true;
        });
      } finally { close(); }
    },
  };
}
