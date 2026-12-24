// SPDX-License-Identifier: AGPL-3.0-or-later
// Optional real-server smoke test. Run with Node 24 and Playwright Chromium:
// node tests/panel_browser.mjs /path/to/compiled/server
// The server and all records are disposable. Never pass an existing instance.
import {strict as assert} from 'node:assert';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdtemp, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {DatabaseSync} from 'node:sqlite';
import {test} from 'node:test';
import {chromium} from 'playwright';

async function fixture(t) {
  const root = await mkdtemp(join(tmpdir(), 'ccp-panel-'));
  const browser = await chromium.launch();
  const env = {...process.env, CCP_MAX_CONNECTIONS: '73', CCP_MANAGER: 'local'};
  delete env.CCP_MANAGER_CHAT_SOCKET;
  const child = spawn(resolve(process.argv[2] ?? 'target/debug/server'), [
    'up', '--data-dir', root, '--https-listen', '127.0.0.1:0',
    '--mtls-listen', '127.0.0.1:0', '--name', '127.0.0.1',
  ], {env, stdio: ['ignore', 'pipe', 'ignore']});
  const exit = once(child, 'close');
  t.after(async () => {
    await browser.close();
    if (child.exitCode === null) child.kill('SIGINT');
    await exit;
    await rm(root, {recursive: true, force: true});
  });
  let address;
  for await (const line of createInterface({input: child.stdout})) {
    if (line.startsWith('Open: ')) { address = new URL(line.slice(6)); break; }
  }
  assert.equal(address?.hostname, '127.0.0.1');
  assert.equal(address.protocol, 'https:');
  const errors = [];
  async function open(path) {
    const context = await browser.newContext({
      ignoreHTTPSErrors: true, reducedMotion: 'reduce', viewport: {width: 1360, height: 880},
    });
    await context.route('**/*', route => new URL(route.request().url()).origin === address.origin
      ? route.continue() : route.abort());
    const page = await context.newPage();
    page.setDefaultTimeout(10000);
    page.on('pageerror', error => errors.push(error.name));
    await page.goto(new URL(path, address).href);
    return page;
  }
  const page = await open(address);
  await page.locator('#setup-workspace').fill('Atlas');
  await page.locator('#setup-operator').fill('Sam');
  const claimed = page.waitForResponse(r => r.url().endsWith('/setup/claim'));
  await button(page, 'Create workspace').click();
  const {data} = await (await claimed).json();
  await page.getByRole('checkbox').check();
  await button(page, 'Open workspace').click();
  await page.getByRole('heading', {name: 'Overview', exact: true}).waitFor();
  return {page, open, errors, account: data, dbPath: join(root, 'ccp.sqlite3')};
}

const button = (area, name) => area.getByRole('button', {name, exact: true});
async function navigate(page, name) {
  const nav = page.getByRole('navigation', {name: 'Main'});
  await button(nav, name).click();
  await button(nav, name).and(page.locator('[aria-current="page"]')).waitFor();
}

test('workspace, instance and migrated owner flows in the embedded panel', {timeout: 100000}, async t => {
  const {page, open, account, dbPath, errors} = await fixture(t);
  const db = new DatabaseSync(dbPath);
  t.after(() => db.close());
  // A migrated workspace may have no current owner. Only seed the test database.
  const unowned = crypto.randomUUID();
  db.prepare("INSERT INTO ccp_workspaces(id,name,state) VALUES(?,?,'archived')").run(unowned, 'Unassigned');

  await navigate(page, 'Context');
  for (const [kind, name] of [['shelf', 'Observations'], ['book', 'Visits']]) {
    await button(page, 'New ' + kind).click();
    await page.locator('#create-' + kind + '-name').fill(name);
    await button(page, 'Create ' + kind).click();
  }
  await button(page, 'New entry').click();
  await page.locator('#entry-name').fill('Day one');
  await page.locator('#entry-text').fill('First draft');
  await button(page, 'Create entry').click();
  await button(page, 'Edit entry').click();
  await page.locator('#entry-text').fill('Revised notes');
  await button(page, 'Save new revision').click();
  await page.getByText('Revised notes', {exact: true}).first().waitFor();
  await button(page, 'Archive entry').click();
  const confirm = page.getByRole('dialog');
  await confirm.getByText(/permanent/i).waitFor();
  await button(confirm, 'Archive entry').click();
  await page.getByText('Entry archived', {exact: true}).first().waitFor();
  await button(page, 'Archived entries').click();
  await page.getByText('Day one', {exact: true}).first().click();
  await button(page, 'Restore entry').click();
  await button(confirm, 'Restore entry').click();
  await button(page, 'Edit entry').waitFor();

  await navigate(page, 'Guidance');
  const guidance = page.locator('#guidance-workspace');
  await guidance.fill('# Field guide\n\nShare verified observations.');
  await page.getByRole('tab', {name: 'Preview', exact: true}).click();
  await page.getByRole('heading', {name: 'Field guide'}).waitFor();
  await button(page, 'Save guidance').click();
  await page.getByText(/^Saved revision/).first().waitFor();
  await navigate(page, 'Settings');
  assert.equal(await button(page, 'Server details').count(), 0);
  await button(page, 'Set up timed cleanup').click();
  await page.locator('#retention-duration').fill('21');
  await page.locator('#retention-card input[type=checkbox]').check();
  await button(page, 'Enable timed cleanup').click();
  await button(page, 'Disable timed cleanup').click();
  await button(confirm, 'Disable timed cleanup').click();
  await button(page, 'Set up timed cleanup').waitFor();

  const instance = await open('/admin/');
  await instance.locator('#key').fill(account.instance_admin_key.secret);
  await button(instance, 'Sign in').click();
  await navigate(instance, 'Server details');
  await instance.getByText('73', {exact: true}).waitFor();
  await navigate(instance, 'Workspaces');
  await button(instance, 'New workspace').click();
  await instance.locator('#create-workspace-name').fill('Estuary');
  await instance.locator('#create-workspace-identity').selectOption('existing');
  await instance.locator('#create-workspace-owner').fill(account.principal_id);
  await instance.locator('#create-workspace-expiry').selectOption('custom');
  const until = new Date(Date.now() + 3 * 86400000).toISOString().slice(0, 16);
  await instance.locator('#create-workspace-until').fill(until);
  await button(instance, 'Create workspace').click();
  await button(instance, "I've stored it, dismiss").click();
  const row = db.prepare("SELECT owner_admin_id, expires_at FROM ccp_workspaces w JOIN ccp_admin_keys k ON w.id=k.workspace_id WHERE w.name='Estuary'").get();
  assert.equal(row.owner_admin_id, account.principal_id);
  assert.ok(row.expires_at > Date.now() / 1000);

  await button(instance, 'Open Unassigned').click();
  await button(instance, 'Appoint a first owner').click();
  await button(instance, 'Appoint first owner').click();
  await instance.locator('#first-owner').fill('Ivy');
  const owner = () => db.prepare('SELECT owner_admin_id FROM ccp_workspaces WHERE id=?').get(unowned).owner_admin_id;
  await button(instance, 'Review appointment').click();
  await button(instance.getByRole('dialog'), 'Cancel').click();
  assert.equal(owner(), null);
  await button(instance, 'Review appointment').click();
  await button(instance.getByRole('dialog'), 'Appoint owner').click();
  await button(instance, "I've stored it, dismiss").click();
  assert.ok(owner());

  await navigate(instance, 'Workspaces');
  await instance.route('**/admin/workspaces/inspect', async route => {
    await new Promise(done => setTimeout(done, 500));
    await route.continue();
  }, {times: 1});
  await button(instance, 'Open Atlas').click();
  await instance.getByRole('heading', {name: 'Overview', exact: true}).waitFor();
  await navigate(instance, 'Settings');
  await instance.getByText('Connections', {exact: true}).waitFor();
  assert.deepEqual(errors, []);
});
