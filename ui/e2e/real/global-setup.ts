import { execFileSync, spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

export interface Stack {
  window: string;
  login_url: string;
  control: string;
  vault_url: string;
  email: string;
  password: string;
  totp: string | null;
  data_dir: string;
  pid: number;
}

const REPO = path.resolve(process.cwd(), '..');

function exePath(): string {
  const target = process.env.CARGO_TARGET_DIR ?? path.join(REPO, 'target');
  return path.join(target, 'debug', 'examples', process.platform === 'win32' ? 'dev_stack.exe' : 'dev_stack');
}

export default async function globalSetup() {
  if (!process.env.DEV_STACK_SKIP_BUILD) {
    execFileSync('cargo', ['build', '-p', 'daemon', '--example', 'dev_stack', '--features', 'testkit'], { cwd: REPO, stdio: 'inherit' });
  }
  const sbTmp = process.env.VW_MCP_BROKER_TMP ?? path.join(os.tmpdir(), 'sb-ui-e2e');
  fs.mkdirSync(sbTmp, { recursive: true });
  const env: NodeJS.ProcessEnv = { ...process.env, VW_MCP_BROKER_TMP: sbTmp, VW_MCP_BROKER_NO_BROWSER: '1', VW_MCP_BROKER_LANG: 'en', VW_MCP_BROKER_VERIFIER: 'approve', VW_MCP_BROKER_SESSION: 'screen' }; // daemon texts (errors, notices) are English, not the OS language; the person at the screen says yes to every question of the system (the real dialogs do not run here)
  delete env.VW_MCP_BROKER_UI_DIR; // the embedded build is tested, not a directory on disk
  const args = ['--approval-timeout', process.env.DEV_STACK_APPROVAL_TIMEOUT ?? '15'];
  const child = spawn(exePath(), args, { env, stdio: ['pipe', 'pipe', 'inherit'] });

  const line = await new Promise<string>((resolve, reject) => {
    let buf = '';
    const timer = setTimeout(() => reject(new Error('dev_stack did not print the addresses within 60 s')), 60_000);
    child.stdout.on('data', (d: Buffer) => {
      buf += d.toString('utf8');
      const nl = buf.indexOf('\n');
      if (nl >= 0) {
        clearTimeout(timer);
        resolve(buf.slice(0, nl));
      }
    });
    child.on('exit', (code) => reject(new Error(`dev_stack exited: ${code}`)));
  });
  const stack = JSON.parse(line) as Stack;
  process.env.DEV_STACK = line;
  child.stdout.resume();

  // teardown: "quit" on stdin, the daemon stops and erases the temporary data
  return async () => {
    child.stdin.write('quit\n');
    child.stdin.end();
    const done = new Promise<void>((r) => child.on('exit', () => r()));
    const killed = await Promise.race([done.then(() => false), new Promise<boolean>((r) => setTimeout(() => r(true), 15_000))]);
    if (killed) {
      child.kill();
      fs.rmSync(path.dirname(stack.data_dir), { recursive: true, force: true });
    }
  };
}
