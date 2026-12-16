// Uses an already-installed browser and the real React picker. No downloads,
// provider calls, native accounts, or dependency additions.
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { createServer } from 'vite';

const candidates = [process.env.WARDLIGHT_TEST_BROWSER, '/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser', 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe', 'C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe'].filter(Boolean);
const browser = candidates.find(path => existsSync(path));
if (!browser) throw Error('Install a Chromium browser or set WARDLIGHT_TEST_BROWSER to its executable. CI uses the preinstalled browser.');
const profile = await mkdtemp(join(tmpdir(), 'wardlight-picker-'));
let server;
try {
  server = await createServer({ logLevel: 'error', server: { host: '127.0.0.1', port: 0, strictPort: false, open: false } });
  await server.listen();
  const url = new URL('tests/revision-picker.html', server.resolvedUrls.local[0]).href;
  const testUrl = new URL(url);
  if (process.argv.includes('--workspace')) testUrl.searchParams.set('workspace-only', '');
  else if (process.argv.includes('--picker')) testUrl.searchParams.set('picker-only', '');
  else if (process.argv.includes('--localization')) testUrl.searchParams.set('localization-only', '');
  else if (process.argv.includes('--layout')) testUrl.searchParams.set('layout-only', '');
  else if (process.argv.includes('--settings')) testUrl.searchParams.set('settings-only', '');
  if (process.argv.includes('--layout') && process.argv.includes('--narrow')) testUrl.searchParams.set('narrow-layout', '');
  if (process.argv.includes('--hungarian')) testUrl.searchParams.set('language', 'hu');
  const preview = process.argv.find(arg => arg.startsWith('--preview='))?.slice('--preview='.length);
  if (preview) testUrl.searchParams.set('preview', preview);
  const focused = process.argv.includes('--layout') || process.argv.includes('--settings') || process.argv.includes('--localization') || process.argv.includes('--workspace');
  const windowSize = process.argv.includes('--narrow') ? '390,840' : process.argv.includes('--compact') ? '800,640' : '1180,840';
  // The full suite includes both UI languages, workspace races, and Git-date
  // fixtures. Keep cold CI startup from exhausting its virtual-time allowance.
  const virtualTimeBudget = focused ? 15000 : 60000;
  const args = ['--headless', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--disable-background-networking', `--user-data-dir=${profile}`, `--window-size=${windowSize}`, `--virtual-time-budget=${virtualTimeBudget}`, '--dump-dom'];
  if (process.env.WARDLIGHT_TEST_SCREENSHOT) args.push(`--screenshot=${resolve(process.env.WARDLIGHT_TEST_SCREENSHOT)}`);
  args.push(testUrl.href);
  const { stdout } = await promisify(execFile)(browser, args, { timeout: 45000, maxBuffer: 2_000_000, windowsHide: true });
  const text = stdout.match(/<script id="revision-picker-result" type="application\/json">([\s\S]*?)<\/script>/)?.[1];
  if (!text) {
    const progress = stdout.match(/<script id="revision-picker-progress" type="application\/json">([\s\S]*?)<\/script>/)?.[1];
    throw Error(`Revision picker browser checks did not complete.${progress ? ` Last progress: ${progress}` : ' Test module did not report progress.'}`);
  }
  const result = JSON.parse(text);
  if (!result.passed) throw Error(`${result.failure}\nPassed before failure: ${result.checks.join('; ')}`);
  console.log(`Frontend: ${result.checks.length} browser checks passed${process.argv.includes('--settings') ? ' (Settings)' : ''} (${result.elapsedMs} ms virtual time).`);
} finally {
  await server?.close();
  await rm(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
