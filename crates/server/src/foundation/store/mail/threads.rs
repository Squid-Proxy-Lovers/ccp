// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

impl Inbox<'_> {
    pub(super) fn deliver(&self, agent: &str, body: &str) -> anyhow::Result<String> {
        let Reply::Sent { message_id, .. } =
            self.enqueue(agent, body, &Uuid::new_v4().to_string(), false)?
        else {
            anyhow::bail!("missing queue receipt")
        };
        Ok(message_id)
    }

    pub(super) fn broadcast(&self, body: &str, group_id: Option<&str>) -> anyhow::Result<String> {
        if body.trim().is_empty() || body.len() > 4096 {
            return Err(ContentError::InvalidInput.into());
        }
        let Reply::Directory { agents } = self.directory()? else {
            anyhow::bail!("missing directory")
        };
        let group = group_id.map(|id| self.require_group(id)).transpose()?;
        let mut count = 0;
        // Each recipient gets an independent private root. A reply to one
        // broadcast delivery cannot reveal any other recipient or reply.
        for agent in agents.iter().filter(|name| *name != self.agent) {
            if group.as_ref().is_some_and(|g| !g.members.contains(agent)) {
                continue;
            }
            self.deliver(agent, body)?;
            count += 1;
        }
        if count == 0 {
            return Err(ContentError::NotFound.into());
        }
        self.event("broadcast", &format!("Broadcast to {count} agent(s)"))?;
        Ok(Uuid::new_v4().to_string())
    }

    pub(super) fn reply(&self, parent: &str, body: &str) -> anyhow::Result<String> {
        let parent = operation_id(parent)?;
        let (root, to): (String, String) = self
            .db
            .query_row(
                "SELECT coalesce(thread_id,message_id),sender FROM ccp_mail
              WHERE workspace_id=? AND message_id=? AND recipient=? AND admin_key_id IS NULL",
                params![self.workspace, parent, self.agent],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .ok_or(ContentError::NotFound)?;
        let id = self.deliver(&to, body)?;
        self.db.execute(
            "UPDATE ccp_mail SET thread_id=?,reply_to=? WHERE workspace_id=? AND message_id=?",
            params![root, parent, self.workspace, id],
        )?;
        self.event("message", "Replied to a direct message")?;
        Ok(id)
    }

    pub(super) fn thread(&self, message: &str) -> anyhow::Result<Reply> {
        let message = operation_id(message)?;
        let root: String = self
            .db
            .query_row(
                "SELECT coalesce(thread_id,message_id) FROM ccp_mail
            WHERE workspace_id=?1 AND message_id=?2 AND (sender=?3 OR recipient=?3)",
                params![self.workspace, message, self.agent],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(ContentError::NotFound)?;
        let mut messages=self.db.prepare("SELECT message_id,sender,recipient,body,sent_at,reply_to FROM ccp_mail
            WHERE workspace_id=?1 AND (thread_id=?2 OR message_id=?2) AND (sender=?3 OR recipient=?3) ORDER BY sequence DESC LIMIT 33")?
            .query_map(params![self.workspace,root,self.agent],|r|Ok(ThreadMessage{
                message_id:r.get(0)?,sender:r.get(1)?,recipient:r.get(2)?,body:r.get(3)?,sent_at:r.get(4)?,reply_to:r.get(5)?
            }))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let truncated = messages.len() > 32;
        messages.truncate(32);
        messages.reverse();
        Ok(Reply::Thread {
            thread_id: root,
            messages,
            truncated,
        })
    }
}
