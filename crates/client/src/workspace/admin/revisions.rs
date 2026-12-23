// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{
    Result, Session, UNKNOWN,
    args::{Guidance, Scope, Shelf, Shelves, Transition},
    files, output,
};
use protocol::workspace::{content, guidance};

impl Scope {
    fn matches(&self, value: &guidance::Scope) -> bool {
        match value {
            guidance::Scope::Global {} => self.workspace_id.is_none(),
            guidance::Scope::Workspace { workspace_id } => self
                .workspace_id
                .is_some_and(|id| id.to_string() == *workspace_id),
        }
    }
}

impl Shelf {
    fn matches(&self, state: &content::ShelfState) -> bool {
        self.workspace.workspace_id.to_string() == state.workspace_id
            && self.shelf_id.to_string() == state.shelf_id
    }
}

impl Session {
    pub(super) async fn guidance(&self, args: Guidance) -> Result<String> {
        match args {
            Guidance::Get(scope) => {
                let request = self.post(
                    "guidance/get",
                    guidance::Get {
                        workspace_id: scope.workspace_id.map(|id| id.to_string()),
                    },
                );
                let bundle: guidance::Bundle = self.send(request, false).await?;
                if !matches!(bundle.global.scope, guidance::Scope::Global {})
                    || bundle.workspace.is_some() != scope.workspace_id.is_some()
                    || bundle
                        .workspace
                        .as_ref()
                        .is_some_and(|board| !scope.matches(&board.scope))
                {
                    return Err("guidance_scope_mismatch");
                }
                output(bundle)
            }
            Guidance::Save {
                scope,
                text_file,
                change,
            } => {
                let text = files::read(&text_file, 8192).map_err(|_error| "invalid_text_file")?;
                if super::sensitive(&text) {
                    return Err("sensitive_guidance_refused");
                }
                let body = guidance::Save {
                    scope: match scope.workspace_id {
                        Some(id) => guidance::Scope::Workspace {
                            workspace_id: id.to_string(),
                        },
                        None => guidance::Scope::Global {},
                    },
                    operation_id: change.operation_id.to_string(),
                    expected_revision: change.expected_revision,
                    text,
                };
                let request = self.post("admin/guidance/save", &body);
                let receipt: guidance::Receipt = self.send(request, true).await?;
                if !scope.matches(&receipt.scope)
                    || receipt.operation_id != body.operation_id
                    || receipt.revision != body.expected_revision + 1
                {
                    return Err(UNKNOWN);
                }
                output(receipt)
            }
        }
    }

    pub(super) async fn shelves(&self, args: Shelves) -> Result<String> {
        match args {
            Shelves::State(shelf) => {
                let request = self.post(
                    "content/shelves/state",
                    content::NodeTarget {
                        workspace_id: shelf.workspace.workspace_id.to_string(),
                        node_id: shelf.shelf_id.to_string(),
                    },
                );
                let state: content::ShelfState = self.send(request, false).await?;
                if !shelf.matches(&state) {
                    return Err("shelf_mismatch");
                }
                output(state)
            }
            Shelves::Archive(args) => self.transition(args, true).await,
            Shelves::Restore(args) => self.transition(args, false).await,
        }
    }

    async fn transition(&self, args: Transition, archived: bool) -> Result<String> {
        let body = content::ShelfTransition {
            workspace_id: args.shelf.workspace.workspace_id.to_string(),
            shelf_id: args.shelf.shelf_id.to_string(),
            operation_id: args.change.operation_id.to_string(),
            expected_revision: args.change.expected_revision,
            archived,
        };
        let request = self.post("admin/content/shelves/transition", &body);
        let receipt: content::ShelfTransitionReceipt = self.send(request, true).await?;
        if !args.shelf.matches(&receipt.result)
            || receipt.operation_id != body.operation_id
            || receipt.result.revision != body.expected_revision + 1
            || receipt.result.archived != archived
        {
            return Err(UNKNOWN);
        }
        output(receipt)
    }
}
