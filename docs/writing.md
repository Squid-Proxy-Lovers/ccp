# Maintain the development guides

[Documentation index](README.md) · [Development guide](development.md)

## Place the explanation near its reader

| Reader's question | Best location | Evidence to include |
| --- | --- | --- |
| Should an instruction load automatically or become a check? | [Agent authoring](agent-authoring.md) | A concrete failure, a focused test or a blinded comparison |
| How do I install or operate this? | Product guide under `docs/` | Prerequisites, a working command, expected effect and recovery |
| Where should I make this change? | Crate README or [request trace](development.md) | Links to the caller, implementation and a relevant test |
| Why does this check happen here? | Rustdoc, docstring or comment at the decision | A concrete failure that reordering or removal would cause |
| What must stay compatible? | Type, fixture or integration test | Accepted and rejected cases, including earlier data when applicable |
| What should I run first? | [Change guide](../scripts/guide.py) and [test guide](../tests/README.md) | A public Make target and the behavior it covers |

For example, a reader who gets a timeout after appending text needs to know
which operation to inspect. Explain how to find the original pending intent,
what resume does, and when resolution can cancel a delayed request. Link to
[the recovery procedure](workspace-operation-resolution.md). Keep the exact
binding fields in the typed request and its tests.

## Verify a contribution

1. Choose a unique heading with ordinary words. Link new public pages from
   the [index](README.md). Prefer stable file and heading links over line numbers.
2. Label shell and JSON fences. State the working directory and use fake
   identifiers. Explain the effect before a command that changes persistent data.
3. Run `make check-guides`. Review the reported file, tool or heading. If a
   guide advertises a new Make target, give it a help description in the
   [Makefile](../Makefile) so it appears in `make help`.
4. Verify the procedure itself. A Bash syntax check cannot validate flags
   or prove the command produced the promised result. A link check cannot
   establish whether the destination still explains the intended behavior.

## Extend change suggestions

First add a focused check with a stable target. In
[guide.py](../scripts/guide.py), associate the relevant path patterns with
a guide heading, source entry point and Make targets. Patterns match whole
repository-relative paths and can overlap. Add a representative path to
[the route tests](../tests/test_guide.py). Check the proposed output on a
real example in both text and JSON modes.

```bash
python3 scripts/guide.py crates/server/web/src/App.svelte
python3 scripts/guide.py --json crates/server/web/src/App.svelte
make check-guides
```

The suggestions are advisory. If the change requires a new mandatory gate,
wire it into the [local checks](../Makefile) and [CI](../.github/workflows/ci.yml)
and verify it fails on a deliberately broken fixture.
