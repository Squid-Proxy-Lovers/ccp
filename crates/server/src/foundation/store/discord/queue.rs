// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One consumer per leased instance. The audit high-water mark and coalesced
//! queue commit together. No delivery SQL runs inside a workspace operation.
use super::*;
use rusqlite::TransactionBehavior;

const ATTEMPTS: i64 = 4;
const GAP: i64 = 3;

pub(crate) struct Job {
    route: String,
    row: i64,
    attempt: i64,
    pub url: String,
    pub webhook: String,
    pub channel: String,
    pub summary: &'static str,
    pub panel: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Delivered { reset_after: i64 },
    Unconfirmed,
    Retry,
    Limited { seconds: i64, global: bool },
    Disabled(&'static str),
}

pub(super) fn enqueue(tx: &Transaction<'_>, route: &str, kind: &str) -> Result<()> {
    tx.execute(
        "INSERT INTO ccp_discord_queue(route,kind) VALUES (?1,?2)
         ON CONFLICT(route,kind) DO NOTHING",
        params![route, kind],
    )?;
    Ok(())
}

fn ingest(tx: &Transaction<'_>, route: &str, workspace: &str, update: Option<&str>) -> Result<()> {
    let (mut cursor, json, seen): (i64, String, Option<String>) = tx.query_row(
        "SELECT after_id,events,update_seen FROM ccp_discord_routes WHERE id=?1",
        [route],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let events: Events = serde_json::from_str(&json)?;
    let mut stmt = tx.prepare(
        "SELECT id,kind FROM ccp_discord_activity_feed
         WHERE workspace_id=?1 AND id>?2 ORDER BY id LIMIT 256",
    )?;
    let mut rows = stmt.query(params![workspace, cursor])?;
    let mut pending = Events::default();
    while let Some(row) = rows.next()? {
        cursor = row.get(0)?;
        match row.get::<_, String>(1)?.as_str() {
            "enrollment" => pending.enrollment = events.enrollment,
            "work" => pending.work = events.work,
            "guidance" => pending.guidance = events.guidance,
            _ => {}
        }
    }
    pending.update = update.is_some() && events.update && update != seen.as_deref();
    for (enabled, kind) in [
        (pending.enrollment, "enrollment"),
        (pending.work, "work"),
        (pending.guidance, "guidance"),
        (pending.update, "update"),
    ] {
        if enabled {
            enqueue(tx, route, kind)?;
        }
    }
    tx.execute(
        "UPDATE ccp_discord_routes SET after_id=?2,update_seen=coalesce(?3,update_seen)
                WHERE id=?1",
        params![route, cursor, update.filter(|_| events.update)],
    )?;
    Ok(())
}

fn current(tx: &Transaction<'_>, route: &str, now: i64) -> Result<Option<String>> {
    let Some((ws,key)) = tx.query_row(
        "SELECT workspace_id,key_id FROM ccp_discord_routes WHERE id=?1 AND endpoint IS NOT NULL",
        [route], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()? else {
        return Ok(None);
    };
    if unrestricted_owner_key(tx, Uuid::parse_str(&key)?, Uuid::parse_str(&ws)?, now)? {
        return Ok(Some(ws));
    }
    tx.execute("DELETE FROM ccp_discord_routes WHERE id=?1", [route])?;
    Ok(None)
}

pub(crate) fn claim(
    db: &mut Connection,
    directory: &Path,
    now: i64,
    update: Option<&str>,
) -> Result<Option<Job>> {
    // Avoid taking the SQLite writer lock on idle installations.
    let route = db
        .query_row(
            "SELECT r.id FROM ccp_discord_schedule r JOIN ccp_admin_keys k ON k.id=r.key_id
         WHERE r.endpoint IS NOT NULL AND (k.expires_at<=?1 OR (r.due<=?1 AND (
           EXISTS (SELECT 1 FROM ccp_discord_queue q WHERE q.route=r.id) OR
           EXISTS (SELECT 1 FROM ccp_discord_activity_feed a
                   WHERE a.workspace_id=r.workspace_id AND a.id>r.after_id) OR
           (?2 IS NOT NULL AND json_extract(r.events,'$.update') AND r.update_seen IS NOT ?2))))
         ORDER BY r.next_at,r.id LIMIT 1",
            params![now, update],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    let Some(route) = route else { return Ok(None) };
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let job = if let Some(ws) = current(&tx, &route, now)? {
        prepare(&tx, directory, &route, &ws, now, update)?
    } else {
        None
    };
    tx.commit()?;
    Ok(job)
}

fn prepare(
    tx: &Transaction<'_>,
    directory: &Path,
    route: &str,
    workspace: &str,
    now: i64,
    update: Option<&str>,
) -> Result<Option<Job>> {
    // Recover before ingest so a newer summary cannot coalesce into a row
    // about to be discarded. A POST interrupted after arming is never replayed.
    let interrupted = tx
        .query_row(
            "DELETE FROM ccp_discord_queue WHERE id=(
                SELECT id FROM ccp_discord_queue WHERE route=?1 ORDER BY id LIMIT 1
             ) AND (sending=1 OR attempts>=?2) RETURNING sending",
            params![route, ATTEMPTS],
            |r| r.get::<_, bool>(0),
        )
        .optional()?;
    if let Some(sending) = interrupted {
        let value = if sending { "unconfirmed" } else { "failed" };
        status(tx, route, value, now, GAP)?;
        return Ok(None);
    }
    ingest(tx, route, workspace, update)?;
    let Some((row, kind, attempt)) = tx
        .query_row(
            "SELECT id,kind,attempts FROM ccp_discord_queue WHERE route=?1
         ORDER BY id LIMIT 1",
            [route],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?
    else {
        tx.execute(
            "UPDATE ccp_discord_routes SET next_at=?2 WHERE id=?1",
            params![route, now],
        )?;
        return Ok(None);
    };
    let (channel, webhook, bytes, panel): (String, String, Vec<u8>, Option<String>) = tx
        .query_row(
            "SELECT channel_id,webhook_id,endpoint,panel FROM ccp_discord_routes WHERE id=?1",
            [route],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
    let url = secret::open(directory, &binding(workspace, &channel, route), bytes);
    let Some(url) = url.ok().filter(|v| webhook_id(v) == Some(&webhook)) else {
        disable(tx, route, "storage_error", now)?;
        return Ok(None);
    };
    let summary = match kind.as_str() {
        "enrollment" => "New client enrollment.",
        "work" => "Reported work changed.",
        "guidance" => "Workspace guidance revised.",
        "update" => "A server update is available.",
        "test" => "Discord notification test.",
        _ => return Err(ContentError::InvalidInput.into()),
    };
    tx.execute(
        "UPDATE ccp_discord_queue SET attempts=attempts+1 WHERE id=?1",
        [row],
    )?;
    status(tx, route, "checking", now, 30)?;
    Ok(Some(Job {
        route: route.to_owned(),
        row,
        attempt: attempt + 1,
        url,
        webhook,
        channel,
        summary,
        panel,
    }))
}

/// Re-check after Discord's metadata lookup, immediately before the POST.
/// A disconnect, ownership change, key restriction or rotation fences old jobs.
pub(crate) fn start_send(db: &mut Connection, job: &Job, now: i64) -> Result<bool> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let ready = current(&tx, &job.route, now)?.is_some()
        && tx.execute(
            "UPDATE ccp_discord_queue SET sending=1
           WHERE route=?1 AND id=?2 AND attempts=?3 AND sending=0",
            params![job.route, job.row, job.attempt],
        )? == 1;
    tx.commit()?;
    Ok(ready)
}

fn status(tx: &Transaction<'_>, route: &str, value: &str, now: i64, delay: i64) -> Result<()> {
    tx.execute(
        "UPDATE ccp_discord_routes SET status=?2,status_at=?3,next_at=?4 WHERE id=?1",
        params![route, value, now, now.saturating_add(delay)],
    )?;
    Ok(())
}

fn disable(tx: &Transaction<'_>, route: &str, reason: &str, now: i64) -> Result<()> {
    tx.execute("DELETE FROM ccp_discord_queue WHERE route=?1", [route])?;
    tx.execute(
        "UPDATE ccp_discord_routes SET endpoint=NULL WHERE id=?1",
        [route],
    )?;
    status(tx, route, reason, now, GAP)
}

pub(crate) fn finish(db: &mut Connection, job: &Job, outcome: Outcome, now: i64) -> Result<()> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let route = &job.route;
    let retry =
        matches!(outcome, Outcome::Retry | Outcome::Limited { .. }) && job.attempt < ATTEMPTS;
    let (value, delay) = match outcome {
        Outcome::Disabled(reason) => {
            disable(&tx, route, reason, now)?;
            tx.commit()?;
            return Ok(());
        }
        Outcome::Delivered { reset_after } => ("delivered", reset_after.max(GAP)),
        Outcome::Unconfirmed => ("unconfirmed", GAP),
        Outcome::Retry => (
            "retrying",
            match job.attempt {
                1 => 5,
                2 => 20,
                _ => 60,
            },
        ),
        Outcome::Limited { seconds, .. } => ("rate_limited", seconds.max(GAP)),
    };
    if matches!(
        outcome,
        Outcome::Limited { .. } | Outcome::Delivered { reset_after: 1.. }
    ) {
        let bucket = if matches!(outcome, Outcome::Limited { global: true, .. }) {
            "*"
        } else {
            &job.webhook
        };
        tx.execute("DELETE FROM ccp_discord_limits WHERE until_at<=?1", [now])?;
        tx.execute(
            "INSERT INTO ccp_discord_limits(bucket,until_at) VALUES (?1,?2)
                ON CONFLICT(bucket) DO UPDATE SET until_at=max(until_at,excluded.until_at)",
            params![bucket, now.saturating_add(delay)],
        )?;
    }
    let failed = matches!(outcome, Outcome::Retry | Outcome::Limited { .. }) && !retry;
    let sql = if retry {
        "UPDATE ccp_discord_queue SET sending=0 WHERE route=?1 AND id=?2 AND attempts=?3"
    } else {
        "DELETE FROM ccp_discord_queue WHERE route=?1 AND id=?2 AND attempts=?3"
    };
    if tx.execute(sql, params![route, job.row, job.attempt])? == 1 {
        status(
            &tx,
            route,
            if failed { "failed" } else { value },
            now,
            delay,
        )?;
    }
    tx.commit()?;
    Ok(())
}
