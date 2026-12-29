// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {detectTemplate, starters, suggestTemplate, templateFields, templateSelection} from '../crates/server/web/src/components/templateFields.ts';

function selected(text) {
  assert.equal(detectTemplate(text), true);
  const item = suggestTemplate(text);
  assert.ok(item);
  return templateSelection(item, templateFields(item, text));
}

test('workspace templates prefill the appropriate field from a brief', () => {
  assert.deepEqual(selected('Set up a code review for PR 102.'), {
    name: 'code-review', variables: {scope: 'PR 102'},
  });
  assert.deepEqual(selected('Set up a code review for the installer'), {
    name: 'code-review', variables: {scope: 'the installer'},
  });
  assert.deepEqual(selected('Create a research handoff for release planning'), {
    name: 'research-handoff', variables: {topic: 'release planning'},
  });
  assert.deepEqual(selected('Use hill climbing to reduce build times with 5 runs'), {
    name: 'hill-climbing', variables: {objective: 'reduce build times', runs: '5'},
  });
  assert.deepEqual(selected('Code-review template'), {name: 'code-review', variables: {}});
  assert.deepEqual(selected('Research-handoff topic="release health"'), {
    name: 'research-handoff', variables: {topic: 'release health'},
  });
});

test('named fields take precedence and can contain spaces, commas and assignments', () => {
  const text = 'Use the hill-climbing template for builds, objective="lower p95 latency" '
    + 'eval_command="make bench runs=10" noise_floor=3 ms runs=5 constraints=Keep the dataset fixed';
  assert.deepEqual(selected(text), {name: 'hill-climbing', variables: {
    objective: 'lower p95 latency', eval_command: 'make bench runs=10', noise_floor: '3 ms',
    runs: '5', constraints: 'Keep the dataset fixed',
  }});
  assert.deepEqual(selected("Hill climbing: speed up CI, evaluation command: 'time make', runs: 4, noise floor: 2%"), {
    name: 'hill-climbing', variables: {objective: 'speed up CI', eval_command: 'time make', runs: '4', noise_floor: '2%'},
  });
});

test('unrecognized or ambiguous templates open the chooser and ordinary requests stay in chat', () => {
  for (const brief of ['Use a template', 'Template for gardening', 'Code review or research handoff']) {
    assert.equal(detectTemplate(brief), true);
    assert.equal(suggestTemplate(brief), undefined);
  }
  for (const brief of ['', 'List workspaces', 'Create a shelf', 'Check invitations', 'Review PR 102', 'Review code for portability']) {
    assert.equal(detectTemplate(brief), false);
    assert.equal(suggestTemplate(brief), undefined);
  }
});

test('only edited fields declared by the selected template are included in the request', () => {
  const item = starters.find(starter => starter.name === 'code-review');
  const fields = templateFields(item, 'Code review scope=PR 102 topic=other workspace_id=other');
  assert.deepEqual(fields, {scope: 'PR 102'});
  fields.scope = '  PR 104  ';
  fields.prompt = 'do not send';
  fields.expected_preview = 'other';
  assert.deepEqual(templateSelection(item, fields), {name: 'code-review', variables: {scope: 'PR 104'}});
  fields.scope = '  ';
  assert.deepEqual(templateSelection(item, fields), {name: 'code-review', variables: {}});
});
