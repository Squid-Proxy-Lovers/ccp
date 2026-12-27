// SPDX-License-Identifier: AGPL-3.0-or-later
export const oauthPath = '/api/v1/admin/oauth/';
export const providers = Object.freeze({discord: 'Discord', slack: 'Slack'});
const endpoints = {
  discord: 'https://discord.com/oauth2/authorize',
  slack: 'https://slack.com/openid/connect/authorize',
};

export function enabledProviders(data) {
  return Object.keys(providers).filter(name => Array.isArray(data?.providers) && data.providers.includes(name));
}

export function providerDestination(provider, data, origin) {
  const url = new URL(data.url);
  if (!Object.hasOwn(endpoints, provider) || url.origin + url.pathname !== endpoints[provider]
    || url.hash || url.username || url.password || url.searchParams.getAll('redirect_uri').length !== 1
    || url.searchParams.get('redirect_uri') !== origin + oauthPath + 'callback/' + provider) {
    throw new Error('The sign-in destination could not be verified.');
  }
  return url.href;
}

export async function startProvider(app, provider, intent) {
  if (app.dirty || app.pending || app.deletion || app.hasUnsavedIdentityWork) {
    throw new Error('Finish your work and save any one-time keys before leaving for sign-in.');
  }
  const body = {provider, intent};
  const result = intent === 'login'
    ? await app.wire(oauthPath + 'start', JSON.stringify(body), 'login')
    : await app.request(oauthPath + 'start', body);
  app.effect(() => location.assign(providerDestination(provider, result, location.origin)));
}

// Called during boot, after the regular Strict cookie has been verified again.
// Confirm the exact identity and key before consuming a single-use approval.
export async function reviewProvider(app) {
  try {
    const result = await app.request(oauthPath + 'finish', {});
    if (!Object.hasOwn(providers, result.provider)) throw new Error();
    const name = providers[result.provider];
    if (result.intent === 'test') {
      if (result.provider === 'discord' && typeof result.instance_access === 'boolean') {
        const access = result.instance_access ? 'Your roles pass both sign-in checks.'
          : result.workspace_access ? 'Your roles pass workspace sign-in only.' : 'Your roles block sign-in.';
        app.notice('Discord connected. ' + access + ' No account was linked.', result.instance_access ? 'success' : 'warning');
      } else {
        app.notice(name + ' connection verified. No account was linked.', 'success');
      }
      return;
    }
    if (result.intent !== 'link' || !result.subject || !result.ticket) throw new Error();
    const key = app.session.identity;
    const confirmed = await app.confirmAction({
      title: 'Link ' + name + ' to this key?',
      body: 'This account can sign in with up to this key’s permissions. Only link your own account.',
      details: [
        {label: name + ' user ID', value: result.subject, identifier: true},
        ...(result.tenant ? [{label: result.provider === 'slack' ? 'Workspace ID' : 'Server ID', value: result.tenant, identifier: true}] : []),
        {label: 'Key', value: key.key_name}, {label: 'Key ID', value: key.key_id, identifier: true},
      ],
      confirm: 'Link account',
    });
    if (!confirmed) return;
    await app.request(oauthPath + 'link', {ticket: result.ticket});
    app.notice(name + ' account linked.', 'success');
  } catch (error) {
    if (!app.locked) app.notice(error.status === 409
      ? 'This account or key may already be linked. Unlink the original first.'
      : 'Could not confirm the connection. Check linked accounts before trying again.', 'warning');
  }
}
