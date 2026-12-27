// SPDX-License-Identifier: AGPL-3.0-or-later

// This database belongs only to the sidecar. Never use a CCP data directory.
import { randomBytes } from 'node:crypto';
import { DatabaseSync } from 'node:sqlite';
import { digest, requireValid, seconds, stateFile } from './config.mjs';

export class State {
  constructor(dir) {
    this.db = new DatabaseSync(stateFile(dir), { timeout: 100 });
    this.db.exec(`
      PRAGMA trusted_schema = OFF;
      CREATE TABLE IF NOT EXISTS approvals (
        name TEXT PRIMARY KEY, binding TEXT NOT NULL, challenge TEXT NOT NULL,
        phase TEXT NOT NULL, expires INTEGER NOT NULL
      ) STRICT;
      CREATE TABLE IF NOT EXISTS requests (
        id TEXT PRIMARY KEY, received INTEGER NOT NULL, caller TEXT, workspace TEXT
      ) STRICT;
    `);
  }

  // Persist even denied IDs before making a CCP request. Never evict an
  // unexpired ID under pressure. Keep more than twice the signature window.
  admit(id, link, now = seconds()) {
    this.db.exec('BEGIN IMMEDIATE');
    try {
      this.db.prepare('DELETE FROM requests WHERE received < ?').run(now - 180);
      this.db.prepare('DELETE FROM approvals WHERE expires <= ?').run(now);
      const caller = link ? digest(link.user_id) : null;
      const workspace = link ? digest(link.workspace_id) : null;
      const usage = this.db.prepare(`
        SELECT COUNT(*) AS total, COUNT(*) FILTER(WHERE caller=? AND received>?) AS personal,
          COUNT(*) FILTER(WHERE workspace=? AND received>?) AS shared
        FROM requests
      `).get(caller, now - 60, workspace, now - 60);
      const allowed = usage.personal < 6 && usage.shared < 30;
      const fresh = usage.total < 4096 && this.db.prepare(`
        INSERT OR IGNORE INTO requests VALUES(?,?,?,?)
      `).run(digest(id), now, allowed ? caller : null, allowed ? workspace : null).changes === 1;
      this.db.exec('COMMIT');
      if (!fresh) return 'rejected';
      return allowed ? 'accepted' : 'limited';
    } catch (error) {
      this.db.exec('ROLLBACK');
      throw error;
    }
  }

  start({ name, binding }, expires) {
    const code = randomBytes(16).toString('hex');
    this.db.prepare(`
      INSERT OR REPLACE INTO approvals VALUES(?,?,?,'pending',?)
    `).run(name, binding, digest(code), Math.min(seconds() + 180, expires));
    return code;
  }

  lookup({ name, binding }, phase) {
    return this.db.prepare(`
      SELECT challenge FROM approvals WHERE name=? AND binding=? AND phase=? AND expires>?
    `).get(name, binding, phase, seconds())?.challenge;
  }

  prove({ name, binding }, code) {
    requireValid(this.db.prepare(`
      UPDATE approvals SET phase='verified'
      WHERE name=? AND binding=? AND challenge=? AND phase='pending' AND expires>?
    `).run(name, binding, digest(code), seconds()).changes === 1);
  }

  confirm({ name, binding }, code, expires) {
    const now = seconds();
    requireValid(expires > now && this.db.prepare(`
      UPDATE approvals SET phase='approved', expires=?
      WHERE name=? AND binding=? AND challenge=? AND phase='verified' AND expires>?
    `).run(Math.min(now + 30 * 86400, expires), name, binding, digest(code), now).changes === 1);
  }

  cancel(name, code) {
    this.db.prepare(`
      DELETE FROM approvals WHERE name=? AND challenge=? AND phase!='approved'
    `).run(name, digest(code));
  }

  unlink(name) {
    return this.db.prepare('DELETE FROM approvals WHERE name=?').run(name).changes === 1;
  }

  close() {
    this.db.close();
  }
}
