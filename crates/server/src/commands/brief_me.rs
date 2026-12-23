// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::{cmp::Ordering, collections::HashMap};

use protocol::{RecentEntry, SessionBrief, ShelfOverview};

use super::super::*;

impl ServerState {
    pub async fn brief_me(
        &self,
        session_id: i64,
        auth_context: &ConnectionAuthContext,
    ) -> anyhow::Result<SessionBrief> {
        self.ensure_read_access(session_id, auth_context).await?;

        let sessions = self.sessions.read().await;
        let session = sessions
            .get(&session_id)
            .with_context(|| format!("unknown session id {session_id}"))?;

        let shelves: Vec<ShelfOverview> = session
            .shelves
            .iter()
            .map(|(shelf_name, cached_shelf)| {
                let book_count = session
                    .shelf_book_counts
                    .get(shelf_name)
                    .copied()
                    .unwrap_or(0);
                let entry_count = session
                    .shelf_entry_counts
                    .get(shelf_name)
                    .copied()
                    .unwrap_or(0);
                ShelfOverview {
                    shelf_name: shelf_name.clone(),
                    description: cached_shelf.description.clone(),
                    book_count,
                    entry_count,
                }
            })
            .collect();

        let recent_entries = first_ten_by(session.entries.values(), |a, b| {
            b.updated_at.cmp(&a.updated_at)
        })
        .into_iter()
        .map(|entry| RecentEntry {
            name: entry.name().to_string(),
            description: entry.description.clone(),
            shelf_name: entry.path.shelf_name().to_string(),
            book_name: entry.path.book_name().to_string(),
            updated_at: entry.updated_at.clone(),
        })
        .collect();

        let mut label_counts: HashMap<&str, usize> = HashMap::new();
        for entry in session.entries.values() {
            for label in &entry.labels {
                *label_counts.entry(label.as_str()).or_insert(0) += 1;
            }
        }
        let frequent_labels = first_ten_by(label_counts, |a, b| b.1.cmp(&a.1))
            .into_iter()
            .map(|(label, _)| label.to_owned())
            .collect();

        Ok(SessionBrief {
            session_name: session.metadata.session_name.clone(),
            session_id: session.metadata.session_id,
            total_entries: session.entries.len(),
            total_shelves: session.shelves.len(),
            total_books: session.books.len(),
            shelves,
            recent_entries,
            frequent_labels,
        })
    }
}

/// Equivalent to a stable sort followed by take(10). Keep only the selected
/// rows while holding the session read lock. Equal values stay in input order.
fn first_ten_by<T>(
    items: impl IntoIterator<Item = T>,
    compare: impl Fn(&T, &T) -> Ordering,
) -> Vec<T> {
    const LIMIT: usize = 10;
    let mut best = Vec::with_capacity(LIMIT + 1);
    for item in items {
        if best.len() == LIMIT
            && best
                .last()
                .is_some_and(|last| !compare(&item, last).is_lt())
        {
            continue;
        }
        let position = best.partition_point(|prior| !compare(prior, &item).is_gt());
        best.insert(position, item);
        best.truncate(LIMIT);
    }
    best
}

#[cfg(test)]
mod tests {
    use super::first_ten_by;

    #[test]
    fn bounded_selection_matches_stable_sort_including_ties_at_cutoff() {
        for len in [0, 1, 9, 10, 11, 100, 5000] {
            for groups in [1, 3, 11, 97, 10000] {
                let rows = (0..len).map(|index| ((index * 17) % groups, index));
                let actual = first_ten_by(rows.clone(), |a, b| b.0.cmp(&a.0));
                let mut reference: Vec<_> = rows.collect();
                reference.sort_by_key(|row| std::cmp::Reverse(row.0));
                reference.truncate(10);
                assert_eq!(actual, reference);
            }
        }
    }
}
