# Designing CCP Overview around workspace activity

A workspace owner sees six writes this week. Did work happen every day or in
one burst? Who wrote the entries? Does anything need attention before the next
release?

The previous Overview showed write volume twice, once in a miniature chart
and again in a stacked chart. The time selector sat above both historical
activity and current inventory. A full bar beside the leading writer meant
they ranked first, leaving their share of all writes unclear.

## Five dashboard patterns

| Dashboard | What it does | Decision for CCP |
| --- | --- | --- |
| [GitHub Pulse](https://docs.github.com/en/repositories/viewing-activity-and-data-for-your-repository/using-pulse-to-view-a-summary-of-repository-activity) | Pairs a period summary with a ranked view of contributors. | Keep writers close to the trend and show each writer's share of all writes in the period. |
| [Plausible](https://plausible.io/docs/compare-stats) | Compares a selected range with the preceding range of equal length. | Give the write count a baseline where the server has enough history. |
| [Linear Insights](https://linear.app/docs/insights) | Links chart selections to tabular values so readers can investigate a segment. | Let an owner inspect one day and switch to a table for exact counts. |
| [Vercel Web Analytics](https://vercel.com/docs/analytics/filtering) | Applies a selection across panels that share the same traffic data. | Scope the action filter to activity. The server reports writer totals across all actions and inventory as a current snapshot. |
| [Grafana](https://grafana.com/docs/learning-hub/build-a-dashboard/02-dashboard-design-principles/01-design-choices-and-why-they-matter/) | Explains how a moving baseline in a stacked chart makes individual trends harder to compare. | Use one daily trend. Selecting an action makes a change in revisions easy to spot even when appends dominate. |

## Reading the redesigned Overview

Two aligned columns give the daily trend more space than the supporting
figures. Whitespace groups related numbers. Today, active days and the peak
day show how the work was distributed. The
[seven-day example](../crates/server/tests/workspace_browser/overview.rs)
has six writes across two active days. Five came from one client, about 83%.
The remaining write came from an administrator.

The [overview query](../crates/server/src/foundation/store/overview.rs)
counts retained entry versions. Purging an entry can change historical counts.
The writer list includes up to eight groups, with administrative writes
combined. Write volume alone cannot establish productivity.

Current inventory and access sit apart from the trend. A credential expiring
within seven days warrants an access review. An old status message warrants
a look at **Reported work**. The
[report feed](../crates/server/src/foundation/store/work_status/read.rs)
loads up to 32 uncleared messages in ID order. Freshness describes the
message at the time of the read. Client availability remains unknown.

When a whole period has no writes, the activity panel offers a longer
range. The last active day comes only from a verified preceding period.
With no writers to rank, an unarchived workspace can show up to six
clients from the first 32 grant records. This read skips disabled clients
and revoked grants. **View all** opens the full access list.

## Acceptance checks

- Compare 7 and 30 days with the preceding period when available. Include
  today as a partial UTC day. Omit the comparison at 90 days because the
  server caps each read at 90 days.
- Select an action and check a day's value against the table using keyboard
  and touch. Keep inventory stable when changing the period.
- Distinguish an empty workspace from a failed read. Flag partial report
  coverage when another page exists.
- Verify readable labels on narrow screens, aligned values in both themes,
  and review actions appropriate to the signed-in role.
