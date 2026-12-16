# Write instructions for coding agents

[Documentation index](README.md) · [Writing guide](writing.md) · [Development guide](development.md)

Start with a decision a contributor got wrong. Record the task, the observed
mistake and the result you wanted. If you cannot name a decision the proposed
text would change, leave it out.

## Choose where the rule belongs

| What the next contributor needs | Put it here |
| --- | --- |
| A value must be valid on every request | A type or shared validator, with accepted and rejected fixtures |
| A repeatable check across files | A lint or test run locally and in CI, with a failing example |
| The reason for a surprising implementation choice | A comment beside the decision or a Rustdoc example |
| A way to trace a request or recover from an error | A linked [development guide](development.md) or operator procedure |
| A repeatable task that needs several decisions | An on-demand skill with a narrow trigger, inputs, stopping conditions and verification |
| A judgment required across almost every task | A short candidate for [AGENTS.md](../AGENTS.md), subject to the evaluation below |

For example, when an MCP argument changes, update the caller example in the
[tool reference](tool-call-api.md). The [contract tests](../tests/document_contracts.py)
compare native tool examples with registered schemas. If another mismatch
escapes that check, add a failing fixture and extend the test.

## Budget the context

Count what the host supplies on a fresh task. Include imports, applicable
directory rules and skill descriptions. Record files opened later separately.
Use bytes as a reproducible proxy when token counts are unavailable. Count the
expanded text once for each actual injection. Keep [CLAUDE.md](../CLAUDE.md)
as a single import of the root. The [guide tests](../tests/test_guide.py)
verify that import.

For a task-specific rule, state when it applies, what evidence to inspect,
what to do and how to check the result. Link to the canonical procedure. For
example, a skill for reviewing an uncertain entry write might give this advice.

> When a write loses its reply, compare the original operation and saved
> target. Stop if the bindings differ. Follow the [recovery procedure](workspace-operation-resolution.md)
> before resolving anything. Verify the final revision against independent
> history in a disposable fixture.

Keep deterministic steps in a script. Put shared Python helpers under
`scripts/` so Ruff and strict mypy check them. Test helpers inside skill
directories separately. Test one matching task and one nearby task that
should leave the skill inactive. A skill's discovery text can cost
context even if its body is never opened.

## Evaluate automatic instructions

Before expanding automatically supplied guidance, run a blinded comparison.
Changing prose in a public reference alone does not require this experiment.

1. **Register the decision first.** Freeze one or two representative tasks,
   stress cases, a ten-point rubric, permitted tools, time limits, exclusions
   and a retention rule. Use a task whose answer is absent from the proposed
   guidance. Include a case where the extra rule could lead to unnecessary work.
2. **Isolate the text.** Use clean commits with identical code and fixtures.
   Compare A (full instructions and skills), B (domain guidance only) and C
   (minimal root without skills or extra guides). The result applies to each
   whole set. To isolate root wording in a separate comparison, keep the
   skills and reference files identical.
3. **Run three fresh sessions per condition per task.** Interleave the order.
   Keep the model, prompt and tools fixed. Allow shell access when the
   hypothesis depends on running a command. Log supplied text, file reads,
   search excerpts and tool failures. Check for access to another run or the
   answer key.
4. **Grade independently.** Give a separate judge the task, rubric, anonymous
   diffs and built artifacts. Strip branch names, hashes and notes. Withhold
   transcripts, scores and the condition key until grading is frozen. Run
   the same automated probes against every artifact and the original base.
5. **Apply the registered rule.** Use this default unless you registered
   a different threshold before running. Take the median of three scores
   per task and average those medians across tasks. Start with C.
   Keep B only if it beats C by the registered margin (default two points).
   Then compare A to the surviving smaller set using the same margin.
   Ties keep the smaller set.

Report each score, context cost and leak finding. If every condition scores
the maximum, the comparison cannot detect improvement. An unopened guide
may still help a human. To measure whether a minimal root helps, include a
separate condition with no root instructions.

## Review and retire guidance

Ask a fresh reviewer to identify the exact decision that changes, a case
where the instruction should stay inactive and the evidence supporting it.
Record the comparison and any omitted checks in the PR. Remove duplicates
when a check takes ownership, revisit rules when the workflow changes and
drop extra automatic text that fails the registered rule.

After [setup](../CONTRIBUTING.md#setup), activate the development environment
and run these commands from the checkout root.

```bash
python3 scripts/guide.py AGENTS.md
python3 scripts/guide.py --json .agents/skills/example/SKILL.md
make check-guides
```

The example skill path need not exist. `make guide` discovers tracked changes
and non-ignored new files. Pass ignored or planned paths explicitly, including
new files under `.claude/skills/`. The [route list](../scripts/guide.py) also
covers directory instructions, Cursor rules and skill support files.

`make check-guides` checks routes and Markdown contracts. Verify host-specific
rule formats and activation in the target host. The local checks do not
launch a model or grade an instruction's effectiveness.
