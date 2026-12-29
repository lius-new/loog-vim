// Builds the package and runs the engine's tests. With a Loog checkout it also runs the
// built component in Loog's extension host:
//   node scripts/test.mjs
//   LOOG_SOURCE=/path/to/loog node scripts/test.mjs
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync} from 'node:child_process';

const root = path.resolve(import.meta.dirname, '..');
const run = (command, args) => execFileSync(command, args, {cwd: root, stdio: 'inherit', windowsHide: true});

run('node', ['scripts/build.mjs']);
run('cargo', ['test', '--locked']);

// The host is linked where tests/host/Cargo.toml looks for it.
const link = path.join(root, '.work/loog-sdk');
const source = process.env.LOOG_SOURCE && path.resolve(process.env.LOOG_SOURCE);
if (source && !fs.existsSync(link)) {
  fs.mkdirSync(path.dirname(link), {recursive: true});
  fs.symlinkSync(source, link, process.platform === 'win32' ? 'junction' : 'dir');
}
if (source && fs.realpathSync.native(link) !== fs.realpathSync.native(source))
  throw new Error('LOOG_SOURCE and .work/loog-sdk name different Loog checkouts');
if (fs.existsSync(link)) run('cargo', ['test', '--manifest-path', 'tests/host/Cargo.toml']);
else console.log('Skipped the host test: set LOOG_SOURCE to a Loog checkout to run it.');
