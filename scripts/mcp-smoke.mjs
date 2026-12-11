// Start Jotly as Claude Desktop does (`<exe> --mcp`, stdio pipes, no shell)
// from a folder with spaces in its name, and check it answers MCP.
// Usage: node scripts/mcp-smoke.mjs <path to the built Jotly executable>
import { spawn } from 'node:child_process';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';

const built = process.argv[2];
if (!built) throw new Error('give the path to the Jotly executable');
const root = mkdtempSync(join(tmpdir(), 'jotly smoke '));
const appDir = join(root, 'Jotly by NexaSecureAI');
const dataDir = join(root, 'data');
mkdirSync(appDir);
mkdirSync(dataDir);
const exe = join(appDir, basename(built));
copyFileSync(built, exe);

const child = spawn(exe, ['--mcp'], {
  stdio: ['pipe', 'pipe', 'pipe'],
  env: { ...process.env, JOTLY_DATA_DIR: dataDir },
  windowsHide: true,
});
child.on('error', (e) => fail(`could not start ${exe}: ${e.message}`));
child.stderr.on('data', (d) => process.stderr.write(d));

const timer = setTimeout(() => fail('no answer within 30 seconds'), 30000);
function fail(msg) {
  console.error(`MCP smoke test FAILED: ${msg}`);
  child.kill();
  process.exit(1);
}

let buf = '';
const waiting = new Map();
child.stdout.on('data', (d) => {
  buf += d.toString('utf8');
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (!line) continue;
    const msg = JSON.parse(line);
    waiting.get(msg.id)?.(msg);
  }
});
let next = 1;
function request(method, params = {}) {
  const id = next++;
  return new Promise((resolve) => {
    waiting.set(id, resolve);
    child.stdin.write(JSON.stringify({ jsonrpc: '2.0', id, method, params }) + '\n');
  });
}

const init = await request('initialize', {
  protocolVersion: '2025-06-18',
  capabilities: {},
  clientInfo: { name: 'smoke', version: '1' },
});
if (init.result?.serverInfo?.name !== 'jotly') fail(`bad initialize answer: ${JSON.stringify(init)}`);
child.stdin.write(JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }) + '\n');
const list = await request('tools/list');
const names = (list.result?.tools ?? []).map((t) => t.name).join(',');
if (names !== 'save_note,list_notebooks') fail(`bad tools: ${names}`);
const call = await request('tools/call', { name: 'list_notebooks', arguments: {} });
const text = call.result?.content?.[0]?.text ?? '';
if (!text.includes("hasn't been opened")) fail(`unexpected tool answer: ${text}`);
const log = readFileSync(join(dataDir, 'claude-connector.log'), 'utf8');
if (!log.includes('started by Claude')) fail(`connector log missing: ${log}`);

clearTimeout(timer);
child.stdin.end();
console.log(`MCP smoke test passed: ${exe} answered initialize, tools/list and tools/call.`);
process.exit(0);
