// The CSS of the remote control page against its browser target: Biome's useBaseline (`biome.jsonc` in the repository
// root) checks every feature; this file runs it, keeps its target equal to `.mwgrc`, and shows that the rule does find
// a feature outside the target (a lint that checks nothing would pass as well). Plain Node: it starts Biome.
//
//   pnpm --dir tools/page-check lint:css

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const pageCheck = join(dirname(fileURLToPath(import.meta.url)), '..');
const root = join(pageCheck, '..', '..');
const config = readFileSync(join(root, 'biome.jsonc'), 'utf8');
const biome = createRequire(join(pageCheck, 'package.json')).resolve('@biomejs/biome/bin/biome');

/** Runs `biome lint` with `cwd` as the project folder, so the configuration found there decides the files. */
function lint(cwd) {
  return spawnSync(process.execPath, [biome, 'lint', '--reporter=json'], { cwd, encoding: 'utf8' });
}

test('biome.jsonc checks against the target of .mwgrc', () => {
  const target = JSON.parse(readFileSync(join(root, '.mwgrc'), 'utf8')).baseline;
  assert.equal(target, 'newly');
  assert.deepEqual(
    [...config.matchAll(/"available":\s*"([^"]+)"/g)].map((m) => m[1]),
    [target],
  );
});

test('every CSS file of the page is within the target', () => {
  const run = lint(root);
  const report = JSON.parse(run.stdout);
  assert.deepEqual(
    report.diagnostics.map((d) => `${d.location.path} ${d.message}`),
    [],
  );
  assert.equal(run.status, 0, run.stderr);
  // The walk reads the stylesheets: a configuration that matches no file would be green as well.
  assert.ok(report.summary.changed + report.summary.unchanged >= 2, JSON.stringify(report.summary));
});

test('useBaseline finds what is outside the target, not what stands inside @supports', (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'pult-baseline-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  mkdirSync(join(dir, 'crates', 'pult-hub', 'ui'), { recursive: true });
  writeFileSync(join(dir, 'biome.jsonc'), config);
  writeFileSync(
    join(dir, 'crates', 'pult-hub', 'ui', 'probe.css'),
    'a { accent-color: red; }\n@supports (accent-color: auto) { b { accent-color: red; } }\n',
  );
  const run = lint(dir);
  assert.equal(run.status, 1, `a feature outside the target makes the step red: ${run.stderr}`);
  const found = JSON.parse(run.stdout).diagnostics.map((d) => `${d.category} ${d.message}`);
  assert.deepEqual(found, ["lint/suspicious/useBaseline CSS property accent-color isn't part of the chosen Baseline."]);
});
