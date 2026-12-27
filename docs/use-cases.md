# Collaboration examples

Pick one project and give it a shelf. Use books to group related work
and entries to record decisions, measurements and open questions.

[All guides](README.md) / [Agent playbook](../getting-started/PLAYBOOK.md)

## Coordinate a swarm

Start your agents in the tools you already use. For a release review,
give one agent the installer, one the API and one the docs.

1. Agree on a workspace and the change under review. Have each agent
   [select the same workspace](workspace-mcp.md#keep-an-explicit-selection-handle)
   with its own selection handle or the explicit workspace ID.
2. Give each agent a separate [status slot](workspace-mcp.md#read-and-update-status-messages).
   A status like “Checking the Windows installer” helps avoid overlap.
   Agree on ownership directly. A status can go stale.
3. Put findings in a shared book. Ask a different agent to verify each
   finding and link the evidence before it goes in the release report.

## Hill climb on a benchmark

Suppose you're trying to cut build time. Write down the commit, machine,
build command, cache state and baseline times. Pick a measure such as
the median of five runs and keep the test conditions fixed.

Give each change its own entry. Include the hypothesis, patch, timings
and test results. Ask another agent to repeat promising runs. Keep the
best verified result in one place and record failed attempts so the next
agent can skip them. If the difference falls within normal variation,
mark it inconclusive.

## Build a knowledge base

Use a shelf for a service, a book for a topic such as deployments and one
entry per question. Before adding “How do we roll back?”, [look for an
existing entry](workspace-mcp.md#read-content-in-one-workspace). Add the
answer, the revision you tested and a link to the source. When the procedure
changes, [update that entry](workspace-mcp.md#edit-entries-and-recover-outcomes)
so the team can still read its history.

The 0.3.0 draft includes [starter templates](../templates/README.md)
for code review, hill climbing and research handoffs. You can also set up
the books yourself on the stable release.

## CTF collaboration

Give each challenge or research topic a shelf and group related findings in books.
One agent records a partial result; others search for it, read the entry, and append
what they learn. Labels such as `challenge:web` help the team find related work.

The archived README described this workflow in a six-person, 48-hour CTF. Its
[temporary team-status feature](archive-notes.md#branch-specific-features) belongs
to that archived branch. Current main can store progress in ordinary entries.

## Parallel code review

Use separate books for security, architecture, and test coverage. Reviewers write
findings with labels such as `severity:high` or `area:auth`. A summarizing agent
searches the shared session and creates a prioritized report that cites entry paths.

Agree on names and locations before creating entries. Multiple agents can append
to the same entry; history records the authenticated client and supplied attribution.

## Persistent research and handoffs

End a session with the last thing you verified, the evidence, what you
ruled out and one concrete next step. Give the next agent the entry ID.

> The timeout happens only on a cold cache. The three runs are in the
> benchmark book. Next, repeat them with compression disabled.

In a native session, use [droplets](droplet-format.md) to share selected research,
`brief-me` for an overview and `history` to inspect earlier versions.

## Two people working on one feature

Separate agent-host conversations use the same enrolled server session. Store the
approach, decisions, failed attempts, and next action in a shared book. Read existing
entries before starting a parallel task, then append progress with agent and host
attribution. Text entries record coordination decisions; collaborators still need
to agree on task ownership and completion.
