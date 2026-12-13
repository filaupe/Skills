// Offline comparison of tool responses on synthetic fixtures. No model or user history.
import { execFileSync } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { readFileSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { Worker } from 'node:worker_threads';
import assert from 'node:assert/strict';

const { values } = parseArgs({ options: {
  baseline: { type: 'string' }, candidate: { type: 'string' },
  'tokenizer-dir': { type: 'string' }, repetitions: { type: 'string', default: '5' },
} });
const reps = Number(values.repetitions);
assert(Number.isInteger(reps) && reps > 0 && reps <= 20, 'Expected 1 to 20 repetitions');
assert(values.baseline && values.candidate && values['tokenizer-dir'],
  'Pass --baseline EXE --candidate EXE --tokenizer-dir TRUSTED_LOCAL_DIRECTORY');
const programs = { baseline: resolve(values.baseline), candidate: resolve(values.candidate) };
const tokenizer = resolve(values['tokenizer-dir']);
const root = fileURLToPath(new URL('../examples/doc-atlas/', import.meta.url));
const large = join(root, 'large-project');
const metadata = join(root, 'metadata-project');
const env = { ...process.env, DOCATLAS_METRICS: '0',
  DOCATLAS_CACHE_CONFIG_DIR: join(tmpdir(), 'docatlas-no-consent-' + randomUUID()) };
delete env.DOCATLAS_CACHE_DIR;
delete env.DOCATLAS_VALIDATION_CACHE_DIR;
const run = (cwd, exe, args) => execFileSync(exe, args, {
  cwd, env, timeout: 30000, encoding: 'utf8', windowsHide: true,
});
const sha256 = file => createHash('sha256').update(readFileSync(file)).digest('hex');
const versions = Object.fromEntries(Object.entries(programs).map(([id, exe]) =>
  [id, { version: run(large, exe, ['--version']).trim(), sha256: sha256(exe) }]));
assert.notEqual(versions.baseline.sha256, versions.candidate.sha256, 'Use distinct builds');

const contracts = [];
for (const area of ['auth', 'payments', 'inventory']) {
  for (const name of readdirSync(join(large, 'docs', area)).sort()) {
    if (!name.endsWith('.md') || name === 'README.md') continue;
    const path = 'docs/' + area + '/' + name;
    const text = readFileSync(join(large, path), 'utf8');
    const [, key, fact] = text.match(/^([a-z]+-[a-z]+): (VALUE-\d+-\d+)\r?$/m);
    contracts.push({ path, key, fact, text });
  }
}
assert.equal(contracts.length, 45);
assert.equal(new Set(contracts.map(c => c.fact)).size, 45);
const questions = [
  'Onde está implementado IsValid?', 'Onde foi implementada AuthService.IsValid?',
  'Where is IsValid implemented?', 'Where is AuthService.IsValid implemented?',
  'Onde está definido IsValid?', 'Where is IsValid defined?',
  'Onde está o método IsValid?', 'Locate the method IsValid.',
];
const rg = (cwd, terms, scope) => run(cwd, 'rg', [
  '--no-config', '--no-heading', '--with-filename', '--line-number', '--color', 'never',
  '--path-separator', '/', '--sort', 'path', ...terms.flatMap(term => ['-e', term]), scope,
]);
const context = (cwd, variant, args) => run(cwd, programs[variant], ['context', '--brief', ...args]);
const declaration = text => text.includes('src/Services/AuthService.cs:4') &&
  text.includes('public static bool IsValid(');

function measure(lane, variant) {
  const responses = [];
  let first = 0, correct = 0;
  const start = performance.now();
  if (lane === 'source') {
    for (const question of questions) {
      const result = variant === 'rg' ? rg(metadata, ['IsValid'], 'src')
        : context(metadata, variant, ['--request', question]);
      responses.push(result);
      if (declaration(result)) { first++; correct++; }
      else if (variant !== 'rg') {
        const retry = context(metadata, variant, ['--symbol', 'IsValid']);
        responses.push(retry);
        if (declaration(retry)) correct++;
      }
    }
  } else {
    const batch = lane === 'single' ? 1 : 5;
    for (let i = 0; i < contracts.length; i += batch) {
      const group = contracts.slice(i, i + batch);
      let result;
      if (variant === 'full') {
        result = group.map(c => readFileSync(join(large, c.path), 'utf8')).join('\n');
      } else if (variant === 'rg') {
        result = rg(large, group.map(c => c.key.replace('-', '[- ]')), 'docs');
      } else {
        result = context(large, variant, group.flatMap(c => lane === 'known'
          ? ['--section', c.path + '#contract'] : ['--query', c.key.replace('-', ' ')]));
      }
      responses.push(result);
      const facts = result.match(/VALUE-\d+-\d+/g) ?? [];
      if (facts.length !== group.length) continue;
      for (const c of group) {
        if (result.includes(c.key + ': ' + c.fact) && (variant === 'full' || result.includes(c.path))) {
          first++; correct++;
        }
      }
    }
  }
  const elapsed = performance.now() - start;
  return { elapsed, first, correct, responses };
}

const worker = new Worker(join(tokenizer, 'tikTokenizerWorker.js'));
let id = 0;
async function invoke(fn, ...args) {
  const reply = once(worker, 'message', { signal: AbortSignal.timeout(30000) });
  worker.postMessage({ id: ++id, fn, args });
  const [message] = await reply;
  assert.equal(message.id, id);
  if (message.err) throw message.err;
  return message.res;
}
const results = [];
try {
  const encoder = await invoke('init', join(tokenizer, 'o200k_base.tiktoken'), 'o200k_base', true);
  assert.deepEqual(await invoke('encode', encoder, 'hello world'), [24912, 2375]);
  for (const [lane, variants] of Object.entries({
    batch: ['full', 'rg', 'baseline', 'candidate'], single: ['baseline', 'candidate'],
    known: ['baseline', 'candidate'], source: ['rg', 'baseline', 'candidate'],
  })) {
    const trials = new Map(variants.map(v => [v, []]));
    for (let rep = 0; rep < reps; rep++) {
      for (const variant of rep % 2 ? [...variants].reverse() : variants) {
        trials.get(variant).push(measure(lane, variant));
      }
    }
    for (const [variant, runs] of trials) {
      const { first, correct, responses } = runs[0];
      for (const run of runs) assert.deepEqual(run.responses, responses, 'Response drift');
      const times = runs.map(run => run.elapsed).sort((a, b) => a - b);
      const median = (times[Math.floor((reps - 1) / 2)] + times[Math.floor(reps / 2)]) / 2;
      let tokens = 0;
      for (const response of responses) tokens += (await invoke('encode', encoder, response)).length;
      results.push({ lane, variant, first, correct, total: lane === 'source' ? questions.length : contracts.length,
        calls: responses.length, tokens, bytes: responses.reduce((n, s) => n + Buffer.byteLength(s), 0),
        median_ms: Number(median.toFixed(1)) });
    }
  }
} finally {
  await worker.terminate();
}
console.log(JSON.stringify({ versions, reps, encoding: 'o200k_base', scope: 'tool response text only', results }, null, 2));
if (results.some(r => r.correct !== r.total || (r.variant === 'candidate' && r.first !== r.total))) process.exitCode = 1;
