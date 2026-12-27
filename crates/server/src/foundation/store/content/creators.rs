// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use protocol::workspace::content::{Creator, CreatorKind};
use std::collections::HashMap;

// The actor recorded at creation is the authority for attribution. Resolve a
// client through the original credential even after key rotation or revocation.
// Use a single indexed query for the authorized page, omitting ambiguous rows.
fn lookup(
    db: &Connection,
    workspace: Uuid,
    action: &str,
    targets: &[String],
) -> anyhow::Result<HashMap<Uuid, Creator>> {
    let mut result = HashMap::new();
    if targets.is_empty() {
        return Ok(result);
    }
    let mut query = db.prepare_cached(
        "SELECT a.target_id, a.actor_kind, COALESCE(p.id,c.id), COALESCE(p.name,c.name), a.creator_agent
         FROM json_each(?1) nodes
         JOIN ccp_access_audit a ON a.id=(
            SELECT min(id) FROM ccp_access_audit
            WHERE workspace_id=?2 AND action=?3 AND target_id=nodes.value
            AND action IN ('create_shelf','create_book') HAVING count(*)=1
         )
         LEFT JOIN ccp_admin_principals p ON a.actor_kind='admin' AND p.id=a.actor_id
         LEFT JOIN ccp_credentials k ON a.actor_kind='credential' AND k.id=a.actor_id
         LEFT JOIN ccp_clients c ON c.id=k.client_id",
    )?;
    let mut rows = query.query(params![
        serde_json::to_string(targets)?,
        workspace.to_string(),
        action
    ])?;
    while let Some(row) = rows.next()? {
        let (Some(id), Some(name)) = (
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
        ) else {
            continue;
        };
        if validate_name(&name).is_err() || parse_id(id.clone()).is_err() {
            continue;
        }
        let kind = match row.get::<_, String>(1)?.as_str() {
            "admin" => CreatorKind::Admin,
            "credential" => CreatorKind::Client,
            _ => continue,
        };
        let agent = row
            .get::<_, Option<String>>(4)?
            .filter(|s| entries::label(s, 256));
        result.insert(
            parse_id(row.get(0)?)?,
            Creator {
                kind,
                id,
                name,
                agent,
            },
        );
    }
    Ok(result)
}

pub(super) fn one<T>(
    db: &Connection,
    workspace: Uuid,
    action: &str,
    id: Uuid,
    node: T,
) -> anyhow::Result<Attributed<T>> {
    let created_by = lookup(db, workspace, action, &[id.to_string()])?.remove(&id);
    Ok(Attributed { node, created_by })
}

pub(super) fn page<T>(
    db: &Connection,
    workspace: Uuid,
    action: &str,
    items: Vec<T>,
    id: impl Fn(&T) -> Uuid,
) -> anyhow::Result<Vec<Attributed<T>>> {
    let targets = items
        .iter()
        .map(|node| id(node).to_string())
        .collect::<Vec<_>>();
    let mut creators = lookup(db, workspace, action, &targets)?;
    Ok(items
        .into_iter()
        .map(|node| Attributed {
            created_by: creators.remove(&id(&node)),
            node,
        })
        .collect())
}

pub(super) fn validate_agent(agent: Option<&str>) -> anyhow::Result<()> {
    if agent.is_some_and(|value| !entries::label(value, 256)) {
        return Err(ContentError::InvalidInput.into());
    }
    Ok(())
}
