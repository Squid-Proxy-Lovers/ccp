// SPDX-License-Identifier: AGPL-3.0-or-later
// Optional smoke test against a production build. Every browser request is
// intercepted, including session reads, API requests and the bundled assets.
import {chromium} from 'playwright';
import assert from 'node:assert/strict';
import {resolve} from 'node:path';

const assets = resolve(process.argv[2] ?? 'crates/server/web/dist');
const browser = await chromium.launch();
const id = crypto.randomUUID(), workspace = {id, name: 'Design <script>', archived: false};
const pairing = '0'.repeat(32);
const account = {
  instance_id: crypto.randomUUID(), csrf_token: 'simulated-session',
  identity: {key_id: 'test', principal_id: 'admin', principal_name: 'Sam', key_name: 'Test', scope: {kind: 'instance'}},
  expires_at: Math.floor(Date.now() / 1000) + 3600,
};
const plans = [], writes = [], failures = [];
const skills = [];
let skillStatus = 'ran';
let denied = true;

async function render(width, manager, permissions, {localChat, broker, origin = 'https://manager.invalid', context} = {}) {
  const page = context ? await context.newPage() : await browser.newPage({viewport: {width, height: 640}, serviceWorkers:'block'});
  page.context().setDefaultTimeout(6000);
  page.context().on('page', child => child.on('pageerror', () => failures.push('popup error')));
  page.on('pageerror', () => failures.push('page error'));
  const session = structuredClone(account);
  if (manager) session.manager = manager;
  if (broker) session.manager_chatgpt = true;
  if (localChat) {
    session.manager_chat = true;
    session.manager_chat_model = 'Qwen2.5 1.5B Instruct';
  }
  if (permissions) {
    session.identity.scope = {kind: 'workspace', workspace_id: id, role: 'admin'};
    session.identity.permissions = permissions;
  }
  await page.context().route('**/*', route => {
    const request = route.request();
    const {origin:target, pathname} = new URL(request.url());
    if (target !== origin) {
      failures.push('unexpected external request');
      return route.abort();
    }
    if (pathname.startsWith('/admin/')) return route.fulfill({
      path: resolve(assets, pathname.slice('/admin/'.length) || 'index.html'),
      headers: {'content-security-policy': "default-src 'self'; connect-src 'self'; form-action 'none'"},
    });
    const ok = data => route.fulfill({json:{api_version:1, data}});
    if (pathname === '/api/v1/admin/session') return ok(session);
    if (pathname === '/api/v1/admin/workspaces') return ok({workspaces:[workspace], next_cursor:null});
    if (pathname === '/api/v1/admin/workspaces/inspect') return ok({workspace});
    if (pathname === '/api/v1/admin/workspaces/overview') {
      const {days} = request.postDataJSON();
      return ok({workspace_id:id, generated_at:1770000000, days, totals:{shelves:2,books:1,entries:1,archived_entries:0},
        access:{active_clients:1,pending_invitations:0,credentials_expiring_within_7d:1}, writers:[],
        activity:Array.from({length:days}, (_, i) => ({day:1770000000+i*86400,create:0,append:0,revise:0,archive:0,restore:0}))});
    }
    if (pathname === '/api/v1/admin/invitations/list') return ok({invitations:[], next_cursor:null});
    if (pathname === '/api/v1/admin/manager/chat') {
      const {question, history} = request.postDataJSON();
      assert.equal(localChat, true);
      assert.ok(!/SECRET/i.test(JSON.stringify(history)));
      if (question === 'Format this') {
        return ok({status:'answered',answer:'**Checklist**\n\n- Read the plan\n- Review the result'});
      }
      if (question === 'Walk me through an example') {
        const steps = Array.from({length:48}, (_, i) => `Step ${i + 1}. Review the example.`);
        return ok({status:'answered', answer:steps.join('\n')});
      }
      return ok({status: 'answered', answer: question === 'Hello there' ? 'Hello Sam' : 'A follow-up answer'});
    }
    if (pathname === '/api/v1/admin/manager') {
      const body = request.postDataJSON();
      if (body.operation === 'prepare') return ok({pairing});
      if (body.operation === 'connect') return ok({status:denied ? 'denied' : 'connected'});
      if (body.operation === 'disconnect') return ok({status:'disconnected'});
      if (body.operation === 'skill') {
        skills.push(body);
        return ok({status:skillStatus});
      }
      plans.push(body);
      if (body.provider === 'codex_cli') {
        return ok({status:'planned', plan:body.topics[0]});
      }
      return ok({status:'planned', plan:'create_workspace'});
    }
    if (pathname === '/api/v1/admin/workspaces/create') {
      writes.push(request.postDataJSON());
      return ok({workspace_id: crypto.randomUUID(), owner_key:'fixture-owner-value'});
    }
    if (pathname === '/api/v1/content/shelves/create') {
      writes.push(request.postDataJSON());
      return route.abort();
    }
    return route.fulfill({status:404, json:{api_version:1, error:{code:'not_found'}}});
  });
  const saved = new Map();
  await page.context().route('**/api/v1/admin/manager/history', route => {
    const {operation, workspace_id, id:chatId, title, expected_revision, messages, query} = route.request().postDataJSON();
    const ok = data => route.fulfill({json:{api_version:1,data}});
    assert.equal(workspace_id, permissions ? id : null);
    const meta = ({messages, ...summary}) => summary;
    if (operation === 'list') return ok({chats: [...saved.values()]
      .filter(row => !query || JSON.stringify(row).toLowerCase().includes(query.toLowerCase())).reverse().map(meta)});
    let chat = saved.get(chatId);
    if (operation === 'get') return ok(chat);
    assert.equal(chat?.revision ?? 0, expected_revision);
    if (operation === 'delete') {
      assert(saved.delete(chatId));
      return ok({id:chatId,deleted:true});
    }
    const history = [...(chat?.messages ?? []), ...(messages ?? [])];
    chat = {id:chatId, title:title ?? chat.title, revision:expected_revision+1, updated_at:Math.floor(Date.now()/1000),
      count:history.length, messages:history};
    saved.set(chatId,chat);
    return ok(meta(chat));
  });
  await page.goto(origin + '/admin/');
  await page.locator('#page-title').waitFor();
  return page;
}

const button = (area, name) => area.getByRole('button', {name, exact:true});
async function open(page) {
  const launcher = button(page, 'Open Manager');
  await launcher.focus();
  await launcher.press('Enter');
  const dialog = page.getByRole('dialog', {name:'Manager',exact:true});
  await dialog.getByText(/active,|active clients?,/).waitFor();
  assert.equal((await dialog.locator('#manager-title').boundingBox()).height, 24);
  assert.equal(await page.evaluate(() => document.activeElement.id), 'manager-question');
  // The drawer translates in from the right. Measure its resting position.
  await dialog.evaluate(el => Promise.all(el.getAnimations().map(animation => animation.finished)));
  assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth));
  return dialog;
}

const continueLabel = 'Continue with ChatGPT';
const localhost = 'https://127.0.0.1:2443';

async function conversationLayout() {
  const page = await render(1440, 'connector', undefined, {localChat:true, broker:true, origin:localhost});
  const dock = await open(page);
  const entry = dock.getByLabel('How can I help?');
  const log = dock.getByRole('log');
  const transcript = dock.locator('[data-manager-transcript]');
  await entry.fill('Hello there');
  await entry.press('Enter');
  await log.getByText(/Hello Sam/).waitFor();

  // Escape belongs to the page when focus is outside the docked conversation.
  await entry.fill('Walk me through an example');
  const filter = page.locator('#workspace-filter');
  await filter.focus();
  await page.keyboard.press('Escape');
  assert(await dock.isVisible());
  assert(await filter.evaluate(el => el === document.activeElement));
  assert.equal(await entry.inputValue(), 'Walk me through an example');
  assert.equal(await log.getByText(/Hello Sam/).count(), 1);

  // A long answer should open at its beginning and offer a way to its end.
  await entry.press('Enter');
  const answer = log.getByText('Step 1. Review the example.', {exact:false});
  await answer.waitFor();
  const jump = button(dock, 'Jump to latest');
  await jump.waitFor();
  const visible = await transcript.boundingBox();
  const reply = await answer.boundingBox();
  assert(reply.y >= visible.y - 1 && reply.y + 20 <= visible.y + visible.height);
  assert(reply.y + reply.height > visible.y + visible.height);
  await jump.click();
  await page.waitForFunction(() => {
    const el = document.querySelector('[data-manager-transcript]');
    return el.scrollHeight - el.clientHeight - el.scrollTop <= 1;
  });

  await page.setViewportSize({width:568, height:320});
  await page.waitForFunction(() => document.querySelector('#manager-panel')?.matches(':modal'));
  await dock.evaluate(el => Promise.all(el.getAnimations().map(animation => animation.finished)));
  await entry.fill('Format this');
  await entry.press('Enter');
  await log.locator('strong').filter({hasText:'Checklist'}).waitFor();
  assert.equal(await log.getByRole('listitem').count(), 2);
  await entry.fill('One more question');
  assert((await transcript.boundingBox()).height > 90);
  for (const control of [entry, button(dock, 'Ask locally')]) {
    assert(await control.evaluate(el => {
      const {left, top, right, bottom} = el.getBoundingClientRect();
      return left >= 0 && top >= 0 && right <= innerWidth && bottom <= innerHeight
        && el.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
    }), 'Composer control should be visible and reachable in landscape');
  }
  await page.close();
}

async function chatgptLogin() {
  const context = await browser.newContext({viewport:{width:375, height:720}, serviceWorkers:'block'});
  const page = await render(375, 'connector', undefined, {context, origin:localhost, broker:true});
  const panel = await open(page);
  const proof = 'a'.repeat(64);
  const callback = 'http://127.0.0.1:1455/auth/callback';
  const authorize = 'https://auth.openai.com/api/accounts/authorize?redirect_uri=' + encodeURIComponent(callback);
  const calls = [];
  let destination = authorize;
  let first = true;
  context.on('request', request => {
    if (request.url().includes(proof) || request.headers().referer?.includes(proof)) failures.push('receipt in URL');
  });
  context.on('console', msg => {
    if ([proof, account.csrf_token, authorize].some(value => msg.text().includes(value))) failures.push('private console output');
  });
  await context.route('**/api/v1/admin/manager', route => {
    const request = route.request();
    const body = request.postDataJSON();
    assert.equal(request.method(), 'POST');
    assert.equal(body.provider, 'chatgpt');
    calls.push(body);
    if (body.operation === 'plan') return route.fallback();
    if (body.operation === 'delegate') {
      return route.fulfill({json:{api_version:1,data:{status:'completed',answer:'**Check** the installer.'}}});
    }
    const data = body.operation === 'prepare' ? {status:'authorize', url:destination}
      : body.operation === 'connect' ? {status:'connected', first} : {status:'disconnected'};
    return route.fulfill({json:{api_version:1, data}});
  });
  // All requests, including the new window's first navigation, stay in the fixture.
  await context.route('https://auth.openai.com/**', route => {
    if (route.request().url() !== authorize) {
      failures.push('unexpected authorization URL');
      return route.abort();
    }
    const {nonce} = calls.findLast(call => call.operation === 'prepare');
    assert.match(nonce, /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/);
    const back = localhost + '/admin/#manager-return=' + nonce + '.';
    return route.fulfill({contentType:'text/html', headers:{'Cross-Origin-Opener-Policy':'same-origin'}, body:
      `<a href="${back}${proof}">Approve</a><a href="${back}cancel">Decline</a>`});
  });

  async function complete(popup, action) {
    await Promise.all([popup.waitForEvent('close'), popup.getByText(action).click()]);
  }

  async function start(dialog) {
    const [popup] = await Promise.all([context.waitForEvent('page'), button(dialog, continueLabel).click()]);
    await popup.getByText('Approve').waitFor();
    assert(await popup.evaluate(() => window.opener === null));
    assert.equal(await button(dialog, 'Connect').count(), 0);
    assert.doesNotMatch(await dialog.innerText(), /pairing code|chatgpt-|connector\.py/i);
    return popup;
  }

  const buttons = await Promise.all([continueLabel, 'Connect a provider'].map(label => button(panel, label).boundingBox()));
  assert.equal(buttons[0].height, buttons[1].height);
  assert.equal(buttons[0].y, buttons[1].y);
  assert(buttons[1].height >= 44 && buttons[1].width >= 44);
  await button(panel, 'Connect a provider').click();
  const primary = button(panel, continueLabel);
  await primary.waitFor();
  assert(await primary.evaluate(el => el === document.activeElement));
  for (const label of ['Claude API', 'OpenAI API', 'Codex CLI']) await button(panel, label).waitFor();
  await page.keyboard.press('Escape');
  // Browser policy can block a popup. Do not start a broker request if it does.
  await page.evaluate(() => {
    const open = window.open;
    window.open = () => { window.open = open; return null; };
  });
  await primary.click();
  await panel.getByText(/Allow pop-ups/).waitFor();
  assert.equal(calls.length, 0);
  // A blank popup is already open while the panel awaits the broker, and Cancel closes it.
  const held = Promise.withResolvers();
  const endpoint = localhost + '/api/v1/admin/manager';
  await context.route(endpoint, async route => { await held.promise; await route.fallback(); }, {times:1});
  const [blank] = await Promise.all([context.waitForEvent('page'), page.waitForRequest(endpoint), primary.click()]);
  assert.equal(blank.url(), 'about:blank');
  const prompt = panel.locator('[data-signin-wait]');
  await prompt.waitFor();
  const body = await panel.locator('[data-manager-transcript]').boundingBox();
  const waiting = await prompt.boundingBox();
  assert(Math.abs(waiting.x + waiting.width/2 - body.x - body.width/2) < 4);
  assert(Math.abs(waiting.y + waiting.height/2 - body.y - body.height/2) < 4);
  assert.equal(await panel.locator('#manager-question').count(), 0);
  await Promise.all([blank.waitForEvent('close'), button(panel, 'Cancel').click()]);
  const release = () => page.waitForResponse(r => r.url() === endpoint && r.request().postDataJSON().operation === 'disconnect');
  const released = release();
  held.resolve();
  await released;
  const cancelled = await start(panel);
  await Promise.all([release(), button(panel, 'Cancel').click()]);
  await panel.getByText(/Sign-in cancelled/).waitFor();
  // An isolated provider tab can outlive the panel request. Its late result must be ignored.
  await complete(cancelled, 'Approve');
  await button(panel, continueLabel).waitFor();

  const declined = await start(panel);
  await Promise.all([release(), complete(declined, 'Decline')]);
  await button(panel, continueLabel).waitFor();
  assert.deepEqual(calls.map(call => call.operation), ['prepare','disconnect','prepare','disconnect','prepare','disconnect']);
  for (let i = 0; i < calls.length; i += 2) assert.deepEqual(calls[i+1], {...calls[i], operation:'disconnect'});

  // A provider URL redirecting anywhere except the local callback must never be opened.
  destination = authorize.replace('127.0.0.1', 'outside.invalid');
  const [rejected] = await Promise.all([context.waitForEvent('page'), release(), primary.click()]);
  if (!rejected.isClosed()) await rejected.waitForEvent('close');
  await button(panel, continueLabel).waitFor();
  assert(!calls.some(call => call.operation === 'connect'));
  destination = authorize;

  // Two independent requests in the same browser session must not consume each other's return.
  const popup = await start(panel);
  const {nonce} = calls.findLast(call => call.operation === 'prepare');
  const other = await context.newPage();
  await other.goto(page.url());
  const otherPanel = await open(other);
  const second = await start(otherPanel);
  const otherNonce = calls.findLast(call => call.operation === 'prepare').nonce;
  assert.notEqual(otherNonce, nonce);
  await complete(popup, 'Approve');
  const notice = page.getByRole('dialog', {name:/using your ChatGPT plan/});
  await notice.waitFor();
  const usage = 'https://chatgpt.com/settings/usage';
  assert.equal(await notice.getByRole('link', {name:'Manage usage'}).getAttribute('href'), usage);
  await button(notice, 'Got it').click();
  const picker = panel.getByRole('button', {name:/Chat mode: GPT-6.3 Astra/});
  await picker.waitFor();
  const mark = picker.locator('svg[viewBox="0 0 180 180"]');
  assert.equal(await mark.count(), 1);
  assert(await mark.locator('path').evaluate(path => path.getBBox().width > 140 && path.getBBox().height > 140));
  assert.equal(await button(panel,'Disconnect').count(), 0);
  assert.equal(await panel.locator('form').getByRole('button',{name:'Manager settings'}).count(), 0);
  await button(panel, 'Manager settings').click();
  await panel.getByText(/Using ChatGPT plan/).waitFor();
  assert.equal(await panel.getByRole('link', {name:'Manage usage'}).getAttribute('href'), usage);
  assert.equal(await button(panel, 'Run CLI skill').count(), 0);
  assert(!(await panel.innerText()).includes(proof));
  await button(panel, 'Close options').click();
  const link = {provider:'chatgpt', nonce, workspace_id:null};
  assert.deepEqual(calls.filter(call => call.operation === 'connect'), [{...link, operation:'connect', topics:[], proof}]);
  await button(otherPanel, 'Cancel').waitFor();
  first = false;
  await complete(second, 'Approve');
  await otherPanel.getByRole('button',{name:/Chat mode: GPT-6.3/}).waitFor();
  await button(otherPanel, 'Manager settings').click();
  await otherPanel.getByText(/Using ChatGPT plan/).waitFor();
  assert.equal(await other.getByRole('dialog', {name:/using your ChatGPT plan/}).count(), 0);
  assert.deepEqual(calls.at(-1), {...link, nonce:otherNonce, operation:'connect', topics:[], proof});
  await button(otherPanel, 'Disconnect').click();
  await otherPanel.getByText(/Disconnected/).waitFor();

  const entry = panel.getByLabel('How can I help?');
  const prior = calls.length;
  await entry.fill('Delegate a plan for the installer');
  await button(panel, 'Review task').click();
  await button(panel, 'Cancel').click();
  assert.equal(calls.length, prior);
  await button(panel, 'Delegate task').click();
  await panel.getByLabel('Task brief').fill('Plan the installer test.');
  assert.equal(calls.length, prior);
  await button(panel, 'Run task').click();
  await button(panel, 'Ask a reviewer').waitFor();
  assert.equal(calls.length, prior + 1);
  assert.deepEqual(calls.at(-1), {...link, operation:'delegate', topics:[],
    task:{role:'planner', brief:'Plan the installer test.', confirmed:true}});
  assert.equal(await button(panel, 'Save to book').count(), 0);
  await button(panel, 'Ask a reviewer').click();
  assert(await panel.getByRole('radio',{name:'Reviewer',exact:true}).isChecked());
  assert((await panel.getByLabel('Task brief').inputValue()).includes('**Check** the installer.'));
  await button(panel, 'Cancel').click();
  assert.equal(calls.length, prior + 1);
  await entry.fill('What model are you?');
  await panel.getByText('Answered locally').waitFor();
  await button(panel, 'Ask locally').click();
  await panel.getByRole('log').getByText(/ChatGPT uses/).waitFor();
  await page.setViewportSize({width:568, height:320});
  await entry.fill('open invitations https://foo.invalid/join#private');
  await panel.getByText('invitations, open', {exact:true}).waitFor();
  const send = button(panel, 'Send previewed topics');
  assert(await send.evaluate(el => {
    const box = el.getBoundingClientRect();
    return box.bottom <= innerHeight && el.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
  }));
  await picker.click();
  assert(await panel.getByRole('radio', {name:/medium/i}).isChecked());
  await panel.locator('[data-compose-menu]').getByText('high', {exact:true}).click();
  assert(await panel.getByRole('radio', {name:/high/i}).isChecked());
  await page.keyboard.press('Escape');
  assert.match(await picker.getAttribute('aria-label'), /high reasoning/);
  await button(panel, 'Manager settings').click();
  await button(panel, 'Disconnect').waitFor();
  await panel.getByRole('link', {name:'Manage usage'}).waitFor();
  await page.keyboard.press('Escape');
  await button(panel, 'Send previewed topics').click();
  await panel.getByText(/I can’t do that here/).waitFor();
  const log = panel.getByRole('log');
  await log.getByText('Topics for ChatGPT').waitFor();
  assert.doesNotMatch(await log.innerText(), /foo.invalid|#private/);
  await page.setViewportSize({width:375, height:640});
  await entry.fill('Show open invitations');
  assert.equal(plans.length, 2);
  assert.deepEqual(plans[1], {...link, operation:'plan', effort:'high', topics:['invitations','open']});
  assert.equal(writes.length, 1);
  await button(panel, 'Manager settings').click();
  await button(panel, 'Disconnect').click();
  await panel.getByText(/Disconnected/).waitFor();
  assert.equal(await entry.inputValue(), '');
  await button(panel, continueLabel).waitFor();
  assert.deepEqual(calls.at(-1), {...link, operation:'disconnect', topics:[]});
  await context.close();
}

try {
  const off = await render(320);
  assert.equal(await button(off, 'Open Manager').count(), 0);
  const create = button(off, 'New workspace');
  await create.waitFor();
  const titleBox = await off.locator('#page-title').boundingBox();
  const actionBox = await create.boundingBox();
  assert(Math.abs(titleBox.y + titleBox.height / 2 - actionBox.y - actionBox.height / 2) < 1);
  const search = off.locator('#workspace-filter');
  await search.fill('no matching item');
  await button(off, 'Clear filters').click();
  assert.equal(await search.inputValue(), '');
  assert(await search.evaluate(el => el === document.activeElement));
  await off.close();

  const desktop = await render(1440, 'local', [], {localChat:true});
  const opener = button(desktop, 'Open Manager');
  // The focus handoff should be quiet at startup but visible to keyboard users.
  const heading = desktop.locator('#page-title');
  await heading.focus();
  const focusStyle = () => heading.evaluate(el => {
    const style = getComputedStyle(el);
    return [style.outlineStyle, style.boxShadow];
  });
  assert.deepEqual(await focusStyle(), ['none', 'none']);
  await desktop.keyboard.press('Tab');
  await heading.focus();
  assert.equal((await focusStyle())[0], 'solid');
  await desktop.route('**/admin/session', async route => {
    await new Promise(resolve => setTimeout(resolve, 180));
    await route.fallback();
  });
  // Clicking back into the page must still work while focus checks the session.
  await opener.evaluate(button => {
    window.dispatchEvent(new Event('focus'));
    return new Promise(resolve => requestAnimationFrame(() => { button.click(); resolve(); }));
  });
  const dock = desktop.getByRole('dialog', {name:'Manager',exact:true});
  await dock.getByText('Workspace overview',{exact:true}).waitFor();
  await dock.evaluate(el => Promise.all(el.getAnimations().map(animation => animation.finished)));
  const bounds = await dock.boundingBox();
  assert.equal(bounds.y, 0);
  assert.equal(bounds.x + bounds.width, 1440);
  assert.equal(bounds.height, 640);
  // The three header areas share a baseline with no permanent bottom rule.
  const chrome = await desktop.evaluate(() => {
    const bar = document.querySelector('.panel-column > header');
    const brand = document.querySelector('aside nav[aria-label="Main"]').previousElementSibling;
    const manager = document.querySelector('#manager-title').parentElement;
    return {
      heights: [brand, bar, manager].map(el => el.getBoundingClientRect().height),
      borders: [brand, bar, manager].map(el => getComputedStyle(el).borderBottomWidth),
      shadow: getComputedStyle(bar).boxShadow,
      sidebarRule: getComputedStyle(brand, '::after').content,
      inset: document.querySelector('#page-title').getBoundingClientRect().left
        - bar.querySelector('[aria-label="Switch workspace, Design <script>"]').getBoundingClientRect().left,
    };
  });
  assert.deepEqual(chrome.heights, [56, 56, 56]);
  assert.deepEqual(chrome.borders, ['0px', '0px', '0px']);
  assert.equal(chrome.shadow, 'none');
  assert.equal(chrome.sidebarRule, 'none');
  assert.equal(chrome.inset, 0);
  const main = await desktop.locator('main').boundingBox();
  assert(main.x + main.width <= bounds.x + 1);
  const entry = dock.getByLabel('How can I help?');
  await entry.fill('what model are you');
  await entry.press('Enter');
  await dock.getByRole('log').getByText(/Qwen2.5 1.5B Instruct/).waitFor();
  await button(dock, 'Manager settings').click();
  await dock.getByText('Detailed', {exact:true}).click();
  await dock.getByRole('switch', {name:'Workspace context'}).click();
  await dock.getByRole('switch', {name:'Enter to send'}).click();
  await button(dock, 'Close options').click();
  await entry.fill('My next question');
  await entry.press('Enter');
  assert.equal(await entry.inputValue(), 'My next question\n');
  const request = desktop.waitForRequest(r=>r.url().endsWith('/manager/chat'));
  await entry.press('Control+Enter');
  const body = (await request).postDataJSON();
  assert.equal(body.response_style, 'detailed');
  assert.equal(body.include_workspace, false);
  assert.deepEqual(body.history, []);
  await dock.getByText('A follow-up answer',{exact:false}).waitFor();
  await button(dock, 'Manager settings').click();
  await dock.getByRole('switch', {name:'Enter to send'}).click();
  await dock.getByRole('switch', {name:'Workspace context'}).click();
  await desktop.keyboard.press('Escape');
  assert.equal(await dock.isVisible(), true);
  await button(dock, 'New conversation').click();
  await entry.fill('Hello there');
  await entry.press('Enter');
  await dock.getByText('Hello Sam', {exact:false}).waitFor();
  await entry.fill('ccp_admin_SECRET');
  await entry.press('Enter');
  await dock.getByText(/Remove links/).waitFor();
  assert.doesNotMatch(await dock.getByRole('log').innerText(), /SECRET/);
  await entry.fill('Another question');
  await entry.press('Shift+Enter');
  assert.equal(await entry.inputValue(), 'Another question\n');
  await button(dock, 'Ask locally').click();
  await dock.getByText('A follow-up answer',{exact:false}).waitFor();
  await button(dock, 'Manager settings').click();
  await desktop.setViewportSize({width:375,height:720});
  await desktop.waitForFunction(() => document.querySelector('#manager-panel')?.matches(':modal'));
  const options = dock.getByRole('dialog', {name:'Manager settings'});
  await options.waitFor();
  assert(await options.evaluate(el => el.contains(document.activeElement)));
  const touchTarget = await button(dock, 'Manager settings').boundingBox();
  assert(touchTarget.width >= 44 && touchTarget.height >= 44);
  await desktop.setViewportSize({width:568,height:320});
  await desktop.waitForFunction(() => innerHeight === 320);
  const menu = await options.boundingBox();
  assert(menu.y >= 0 && menu.y + menu.height <= 320);
  await desktop.keyboard.press('Escape');
  await options.waitFor({state:'hidden'});
  assert(await dock.isVisible());
  await desktop.setViewportSize({width:375,height:720});
  assert.equal(await dock.getByText('Hello Sam',{exact:false}).count(), 1);
  await desktop.keyboard.press('Escape');
  await dock.waitFor({state:'hidden'});
  await opener.click();
  assert.doesNotMatch(await dock.innerText(), /Hello Sam/);
  await desktop.close();

  await conversationLayout();
  const trial = await render(375,'connector',['create_entry','create_book','create_shelf'],{broker:true,origin:localhost});
  const preview = await open(trial);
  const operations = [];
  await trial.route('**/api/v1/admin/workspaces/template-*', r => {
    const req = r.request(), body = req.postDataJSON();
    const applying = req.url().endsWith('template-apply');
    operations.push(body);
    const data = applying ? {workspace_id:id,shelf_id:crypto.randomUUID()} : {
      workspace_id:id,name:'code-review',version:1,description:'Review',expected_preview:'a'.repeat(64),
      shelves:[{name:'code-review: the installer', description:'Review', books:[
        {name:'Tests', description:'Checks',seed_entries:[{name:'Test gaps',description:'',labels:[],text:'Record the results.'}]}]}],
    };
    return r.fulfill({json:{api_version:1,data}});
  });
  const before = plans.length;
  await preview.getByLabel('How can I help?').fill('Set up a code review for the installer');
  await button(preview,'Review template').click();
  assert.equal(await preview.locator('#manager-template-scope').inputValue(),'the installer');
  assert.deepEqual(operations, []);
  await button(preview,'Preview template').click();
  await button(preview,'Apply template').waitFor();
  const selection = {workspace_id:id, name:'code-review', variables:{scope:'the installer'}};
  assert.deepEqual(operations, [selection]);
  await button(preview,'Apply template').click();
  await preview.getByText('Template applied',{exact:true}).waitFor();
  assert.deepEqual(operations, [selection,{...selection,expected_preview:'a'.repeat(64)}]);
  assert.equal(plans.length, before);
  await trial.close();


  const reader = await render(320, 'local', []);
  const warning = reader.getByRole('button', {name:/credential expiring within 7 days/});
  await warning.waitFor();
  if (await reader.evaluate(() => CSS.supports('reading-flow', 'grid-rows'))) {
    await reader.getByRole('tab', {selected:true}).press('Tab');
    assert(await warning.evaluate(el => el === document.activeElement));
  }
  const read = await open(reader);
  assert.equal(await button(read, 'New shelf').count(), 0);
  assert.equal(await button(read, 'Connect a provider').count(), 0);
  await read.getByRole('button', {name:/Scope:/}).click();
  await read.getByText('Read only', {exact:true}).waitFor();
  await reader.keyboard.press('Escape');
  assert(await read.isVisible());
  await read.getByRole('button', {name:/Workspace overview/}).click();
  const result = read.getByRole('region', {name:'Workspace overview'});
  await read.getByRole('log').getByText('1 credential expires within 7 days').waitFor();
  assert.equal(await result.locator('dt').count(), 5);
  assert.deepEqual(await result.locator('dd').allTextContents(), ['2','1','1','1','0']);
  await result.locator('summary').click();
  assert(!(await result.getByText('Shelves').isVisible()));
  await result.locator('summary').click();
  await result.getByText('Shelves').waitFor();
  await button(read, 'Shortcuts').click();
  await button(read, 'Open invitations').click();
  await read.getByText('0 open').waitFor();
  // Results are paged, display only suffixes, and retire the previous Next button.
  const cursor = crypto.randomUUID();
  const requests = [];
  await reader.route('**/api/v1/admin/invitations/list', r => {
    const {after} = r.request().postDataJSON();
    requests.push(after);
    return r.fulfill({json:{api_version:1,data:{
      invitations: after ? [] : [{kind:'initial_group',role:'read_write',secret:'PRIVATE',
        status:{invitation_id:cursor,uses:1,max_uses:3,revoked:false,expired:false,initial_closed:false,
          issuer_authorized:true,expires_at:null,target_client_id:null}}],
      next_cursor:after ? null : cursor,
    }}});
  });
  await button(read, 'Shortcuts').click();
  await button(read, 'Open invitations').click();
  const row = read.getByRole('listitem').filter({hasText:'Read/write'});
  await row.waitFor();
  assert((await row.innerText()).includes(cursor.slice(-8)));
  assert(!(await read.innerText()).includes(cursor));
  assert(!(await read.innerText()).includes('PRIVATE'));
  await button(read, 'Next page').click();
  await read.getByText('0 open on this page').waitFor();
  assert.equal(await button(read, 'Next page').count(), 0);
  assert.deepEqual(requests, [null, cursor]);
  await reader.close();

  const writer = await render(375, 'local', ['create_shelf']);
  const shelf = await open(writer);
  await button(shelf, 'New shelf').click();
  await shelf.getByLabel('Shelf name').fill('Reviews');
  await button(shelf, 'Review change').click();
  assert.equal(writes.length, 0);
  await button(shelf, 'Confirm shelf creation').click();
  await shelf.getByText(/Creation unconfirmed/).waitFor();
  assert.deepEqual(writes, [{workspace_id:id, name:'Reviews', description:''}]);
  assert.equal(await button(shelf, 'Confirm shelf creation').count(), 0);
  await writer.close();

  const page = await render(1280, 'connector', undefined, {broker:true});
  await page.locator('#new-workspace').click();
  const draft = page.locator('#create-workspace-name');
  await draft.fill('Unrelated draft');
  await open(page);
  await page.keyboard.press('Escape');
  await page.locator('dialog[open]').waitFor({state:'hidden'});
  assert.equal(await draft.inputValue(), 'Unrelated draft');
  assert.equal(await button(page, 'Open Manager').evaluate(el => el === document.activeElement), true);
  const panel = await open(page);
  assert.equal(await button(panel, continueLabel).count(), 0);
  for (const fail of [true, false]) {
    denied = fail;
    await button(panel, 'Connect a provider').click();
    assert.equal(await button(panel, continueLabel).count(), 0);
    await button(panel, 'OpenAI API').click();
    await button(panel, 'Connect').click();
    await panel.getByText(fail ? /sign-in failed/ : /OpenAI connected/).waitFor();
  }
  await panel.getByLabel('How can I help?').fill('Set up a workspace for design reviews https://foo.invalid/join#private');
  await panel.getByText('design, reviews, setup, workspaces').waitFor();
  await button(panel, 'Send previewed topics').click();
  await panel.getByLabel('New owner’s name').fill('Sam');
  assert.equal(plans.length, 1);
  assert.deepEqual(plans[0].topics, ['design','reviews','setup','workspaces']);
  assert.doesNotMatch(JSON.stringify(plans), /private|Unrelated|fixture-owner-value/);
  await button(panel, 'Review change').click();
  await button(panel, 'Cancel').click();
  assert.equal(writes.length, 1);
  await button(panel, 'Manager settings').click();
  await button(panel, 'Disconnect').click();
  await panel.getByText(/Disconnected/).waitFor();
  await chatgptLogin();
  await button(panel, 'Shortcuts').click();
  await button(panel, 'New workspace').click();
  await panel.getByLabel('Workspace name').fill('Design reviews');
  await panel.getByLabel('New owner’s name').fill('Sam');
  await button(panel, 'Review change').click();
  await button(panel, 'Confirm workspace creation').click();
  await panel.getByText(/Workspace created/).waitFor();
  assert.equal(writes.length, 2);
  assert.deepEqual(writes[1], {name:'Design reviews', owner:{kind:'new_principal',name:'Sam'},key_expires_at:null});
  assert.doesNotMatch(await panel.innerText(), /fixture-owner-value/);
  await button(panel, 'Close Manager').click();
  await page.getByText('Shown once. Store it privately.').waitFor();
  await button(page, "I've stored it, dismiss").click();
  assert.equal(await draft.inputValue(), 'Unrelated draft');

  for (const [provider, label, binary, permissions, plan, destination] of [
    ['codex_cli', 'Codex CLI', 'codex', [], 'shelves', 'Open Context'],
    ['codex_cli', 'Codex CLI', 'codex', undefined, 'guidance', 'Open Global guidance'],
  ]) {
    const mobile = await render(320, 'connector', permissions, {origin:localhost});
    const drawer = await open(mobile);
    const pair = button(drawer, 'Connect a provider');
    await pair.press('Enter');
    await mobile.waitForFunction(() => document.activeElement.getAttribute('aria-label') === 'Codex CLI');
    await mobile.keyboard.press('Escape');
    await pair.waitFor();
    await pair.press('Enter');
    assert.equal(await button(drawer, 'Claude Code').count(), 0);
    const choicesTitle = drawer.getByRole('heading', {name:'Connect a provider'});
    const summaryBounds = await drawer.locator('section[aria-live]').boundingBox();
    const choicesBounds = await choicesTitle.boundingBox();
    assert.equal(choicesBounds.y - (summaryBounds.y + summaryBounds.height), 24);
    assert.equal(await button(drawer, continueLabel).count(), 0);
    for (const keep of ['Claude API', 'OpenAI API']) {
      assert.equal(await button(drawer, keep).count(), 1);
    }
    const choice = button(drawer, label);
    await choice.waitFor();
    assert((await choice.boundingBox()).height >= 44);
    await choice.press('Enter');
    await drawer.getByText(`${provider}-${pairing}`, {exact:true}).waitFor();
    await drawer.getByText(`python3 -I -S connector.py ${provider} /absolute/private/directory /absolute/path/to/${binary}`, {exact:true}).waitFor();
    await drawer.getByText(/verification request that may be billable/).waitFor();
    await drawer.getByText(/device sign-in/).waitFor();
    assert(await drawer.evaluate(el => [...el.querySelectorAll('code')].every(code => code.getBoundingClientRect().right <= innerWidth)));
    assert.equal(await button(drawer, 'Run CLI skill').count(), 0);
    await button(drawer, 'Connect').click();
    await drawer.getByText(`${label} connected.`, {exact:false}).waitFor();
    assert.doesNotMatch(await drawer.innerText(), new RegExp(pairing));

    const before = skills.length;
    await button(drawer, 'Run CLI skill').click();
    const selector = drawer.getByLabel('Read-only command');
    await selector.waitFor();
    assert.equal(await selector.evaluate(el => el === document.activeElement), true);
    assert.deepEqual(await selector.evaluate(el => [...el.options].map(item => item.value)),
      permissions ? ['grants','guidance','invitations','shelves'] : ['guidance','workspaces']);
    await drawer.getByText(permissions ? id : account.instance_id, {exact:true}).filter({visible:true}).waitFor();
    await drawer.getByText(/separately configured operator key/).waitFor();
    await button(drawer, 'Cancel').click();
    assert.equal(skills.length, before);

    const question = drawer.getByLabel('How can I help?');
    await question.fill(`${plan} https://host.invalid/private`);
    await question.press('Enter');
    await drawer.getByRole('log').getByText(destination, {exact:false}).waitFor();
    await button(drawer, `Review ${plan} skill`).click();
    assert.equal(await selector.inputValue(), plan);
    assert.equal(skills.length, before);
    const sent = plans.at(-1);
    assert.deepEqual(sent, {operation:'plan', provider, nonce:sent.nonce, workspace_id:permissions ? id : null, topics:[plan]});
    skillStatus = 'ran';
    await button(drawer, 'Confirm CLI skill').click();
    await drawer.getByText(/CLI skill ran on the host/).waitFor();
    assert.deepEqual(skills.slice(before), [{...sent, operation:'skill', topics:[], skill:plan}]);
    assert.doesNotMatch(await drawer.innerText(), /host.invalid/);
    for (const status of ['disabled', 'unavailable']) {
      await button(drawer, 'Shortcuts').click();
      await button(drawer, 'Run CLI skill').click();
      await selector.selectOption(permissions ? 'grants' : 'workspaces');
      skillStatus = status;
      await button(drawer, 'Confirm CLI skill').click();
      await drawer.getByText(status === 'disabled' ? /This read is not configured/ : /Connection unconfirmed/).waitFor();
      await button(drawer, 'Manager settings').click();
      assert.equal(await button(drawer, 'Disconnect').count(), status === 'disabled' ? 1 : 0);
      await mobile.keyboard.press('Escape');
      assert.deepEqual(skills.at(-1), {...sent, operation:'skill', topics:[], skill:permissions ? 'grants' : 'workspaces'});
    }
    assert.equal(skills.length, before + 3);
    assert.equal(writes.length, 2);
    await mobile.close();
  }
  assert.deepEqual(failures, []);
  console.log('Manager browser scenarios passed.');
} finally {
  await browser.close();
}
