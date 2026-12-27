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

async function render(width, manager, permissions, localChat = false) {
  const page = await browser.newPage({viewport: {width, height: 640}});
  page.setDefaultTimeout(6000);
  page.on('pageerror', () => failures.push('page error'));
  const session = structuredClone(account);
  if (manager) session.manager = manager;
  if (localChat) {
    session.manager_chat = true;
    session.manager_chat_model = 'Qwen2.5 1.5B Instruct';
  }
  if (permissions) {
    session.identity.scope = {kind: 'workspace', workspace_id: id, role: 'admin'};
    session.identity.permissions = permissions;
  }
  await page.route('**/*', route => {
    const request = route.request();
    const {origin, pathname} = new URL(request.url());
    if (origin !== 'https://manager.invalid') return route.abort();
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
  await page.goto('https://manager.invalid/admin/');
  await page.locator('#page-title').waitFor();
  return page;
}

const button = (area, name) => area.getByRole('button', {name, exact:true});
async function open(page) {
  const launcher = button(page, 'Open Manager');
  await launcher.focus();
  await launcher.press('Enter');
  const dialog = page.getByRole('dialog', {name:'Manager'});
  await dialog.getByText(/active,|active clients?,/).waitFor();
  assert.equal(await page.evaluate(() => document.activeElement.id), 'manager-question');
  // The drawer translates in from the right. Measure its resting position.
  await dialog.evaluate(el => Promise.all(el.getAnimations().map(animation => animation.finished)));
  assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth));
  return dialog;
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

  const desktop = await render(1440, 'local', [], true);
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
  const dock = desktop.getByRole('dialog', {name:'Manager'});
  await dock.getByText('Workspace overview').waitFor();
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
  await button(dock, 'Composer settings').click();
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
  await button(dock, 'Composer settings').click();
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
  await button(dock, 'Composer settings').click();
  await desktop.setViewportSize({width:375,height:720});
  await desktop.waitForFunction(() => document.querySelector('#manager-panel')?.matches(':modal'));
  const options = dock.getByRole('group', {name:'Composer settings'});
  await options.waitFor();
  assert(await options.evaluate(el => el.contains(document.activeElement)));
  const touchTarget = await button(dock, 'Composer settings').boundingBox();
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
  await button(read, 'Open invitations').click();
  await read.getByText('0 open').waitFor();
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

  const page = await render(1280, 'connector');
  await page.locator('#new-workspace').click();
  const draft = page.locator('#create-workspace-name');
  await draft.fill('Unrelated draft');
  await open(page);
  await page.keyboard.press('Escape');
  await page.locator('dialog[open]').waitFor({state:'hidden'});
  assert.equal(await draft.inputValue(), 'Unrelated draft');
  assert.equal(await button(page, 'Open Manager').evaluate(el => el === document.activeElement), true);
  const panel = await open(page);
  for (const fail of [true, false]) {
    denied = fail;
    await button(panel, 'Connect a provider').click();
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
  await button(panel, 'Disconnect').click();
  await panel.getByText(/Disconnected/).waitFor();
  await button(panel, 'Connect a provider').click();
  await button(panel, 'Continue with ChatGPT').click();
  await panel.getByText(`chatgpt-${pairing}`, {exact:true}).waitFor();
  await button(panel, 'Connect').click();
  await panel.getByText(/Using ChatGPT plan/).waitFor();
  assert.equal(await button(panel, 'Run CLI skill').count(), 0);
  assert.equal(await panel.getByRole('link', {name:'Manage usage'}).getAttribute('href'), 'https://chatgpt.com/settings/usage');
  await panel.getByLabel('How can I help?').fill('open invitations https://foo.invalid/join#private');
  await button(panel, 'Send previewed topics').click();
  await panel.getByText(/I can’t do that here/).waitFor();
  assert.equal(plans.length, 2);
  assert.equal(plans[1].provider, 'codex');
  assert.deepEqual(plans[1].topics, ['invitations','open']);
  assert.doesNotMatch(JSON.stringify(plans[1]), /private|chatgpt|Unrelated|fixture-owner-value/);
  assert.equal(writes.length, 1);
  await button(panel, 'Disconnect').click();
  await panel.getByText(/Disconnected/).waitFor();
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
    const mobile = await render(320, 'connector', permissions);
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
    for (const keep of ['Claude API', 'OpenAI API', 'Continue with ChatGPT']) {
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
      assert.equal(await button(drawer, 'Disconnect').count(), status === 'disabled' ? 1 : 0);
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
