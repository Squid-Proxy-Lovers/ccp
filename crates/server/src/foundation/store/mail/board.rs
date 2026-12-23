// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

/// Reserve space for every open task first. Each optional section gets a
/// separate share of the remaining budget so one busy category can't eclipse
/// the others. The HTTP envelope and CLI both have a one MiB limit.
fn page<T: Serialize>(
    rows: impl Iterator<Item = anyhow::Result<T>>,
    limit: usize,
    bytes: usize,
    truncated: &mut bool,
) -> anyhow::Result<Vec<T>> {
    let mut items = Vec::new();
    let mut left = bytes;
    for row in rows {
        let item = row?;
        let size = serde_json::to_vec(&item)?.len() + 1;
        if items.len() == limit || size > left {
            *truncated = true;
            break;
        }
        left -= size;
        items.push(item);
    }
    Ok(items)
}

pub(super) fn read(db: &Connection, workspace: &str, now: i64) -> anyhow::Result<Reply> {
    let mut truncated = false;
    let groups = groups::all(db, workspace)?;
    let mut tasks_stmt=db.prepare("SELECT task FROM ccp_agent_tasks WHERE workspace_id=? ORDER BY (state='completed'),updated_at DESC,rowid DESC LIMIT 65")?;
    let tasks = page(
        tasks_stmt
            .query_map([workspace], |r| r.get::<_, String>(0))?
            .map(|s| Ok(serde_json::from_str::<Task>(&s?)?)),
        64,
        940_000,
        &mut truncated,
    )?;
    let remaining = 1_035_000usize
        .saturating_sub(serde_json::to_vec(&tasks)?.len() + serde_json::to_vec(&groups)?.len());
    let mut caps_stmt=db.prepare("SELECT a.capabilities FROM ccp_agent_capabilities a JOIN ccp_agents b ON a.workspace_id=b.workspace_id AND a.agent=b.name
        JOIN ccp_clients c ON c.id=b.client_id WHERE a.workspace_id=? AND c.disabled=0 AND EXISTS (
            SELECT 1 FROM ccp_grants g WHERE g.client_id=c.id AND g.workspace_id=a.workspace_id AND g.role='read_write' AND g.revoked_at IS NULL) ORDER BY a.agent")?;
    let capabilities = page(
        caps_stmt
            .query_map([workspace], |r| r.get::<_, String>(0))?
            .map(|s| Ok(serde_json::from_str::<Capabilities>(&s?)?)),
        512,
        remaining / 3,
        &mut truncated,
    )?;
    let mut locks_stmt = db.prepare(
        "SELECT agent,repo,path,expires_at FROM ccp_agent_reservations
        WHERE workspace_id=? AND expires_at>? ORDER BY expires_at DESC,repo,path LIMIT 513",
    )?;
    let reservations = page(
        locks_stmt
            .query_map(params![workspace, now], |r| {
                Ok(Reservation {
                    agent: r.get(0)?,
                    repo: r.get(1)?,
                    path: r.get(2)?,
                    expires_at: r.get(3)?,
                })
            })?
            .map(|x| Ok(x?)),
        512,
        remaining / 4,
        &mut truncated,
    )?;
    let mut usage_stmt = db.prepare(
        "SELECT agent,model,input_tokens,output_tokens,cost_micros FROM ccp_agent_usage
        WHERE workspace_id=? ORDER BY agent,model LIMIT 513",
    )?;
    let usage = page(
        usage_stmt
            .query_map([workspace], |r| {
                Ok(Usage {
                    agent: r.get(0)?,
                    model: r.get(1)?,
                    input_tokens: r.get(2)?,
                    output_tokens: r.get(3)?,
                    cost_micros: r.get(4)?,
                })
            })?
            .map(|x| Ok(x?)),
        512,
        remaining / 5,
        &mut truncated,
    )?;
    let mut events_stmt=db.prepare("SELECT at,actor,kind,summary FROM ccp_agent_events WHERE workspace_id=? ORDER BY seq DESC LIMIT 80")?;
    let events = page(
        events_stmt
            .query_map([workspace], |r| {
                Ok(Event {
                    at: r.get(0)?,
                    actor: r.get(1)?,
                    kind: r.get(2)?,
                    summary: r.get(3)?,
                })
            })?
            .map(|x| Ok(x?)),
        80,
        remaining / 5,
        &mut truncated,
    )?;
    Ok(Reply::Board(Box::new(Board {
        observed_at: now,
        groups,
        tasks,
        capabilities,
        reservations,
        events,
        usage,
        truncated,
    })))
}
