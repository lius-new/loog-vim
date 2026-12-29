// Builds dist/loog.vim-<version>-any.loogext: node scripts/build.mjs
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync} from 'node:child_process';
import {pack} from './pack.mjs';

const root = path.resolve(import.meta.dirname, '..');
// The package is extension/ as it is, these files and the component.
const DOCUMENTS = ['README.md', 'CHANGELOG.md', 'LICENSE-MIT', 'LICENSE-APACHE'];
const manifest = JSON.parse(fs.readFileSync(path.join(root, 'extension/manifest.json'), 'utf8'));
const dist = path.join(root, 'dist');
const run = (command, args) => execFileSync(command, args, {cwd: root, stdio: 'inherit', windowsHide: true});

run('cargo', ['build', '--locked', '--release', '--target', 'wasm32-unknown-unknown', '--target-dir', 'target']);
const component = path.join(root, '.work/client/extension.wasm');
fs.mkdirSync(path.dirname(component), {recursive: true});
run('cargo', ['run', '--quiet', '--locked', '--release', '--target-dir', 'target', '-p', 'componentize', '--',
  'target/wasm32-unknown-unknown/release/loog_vim.wasm', component]);

const folder = path.join(dist, 'package');
fs.rmSync(dist, {recursive: true, force: true});
fs.cpSync(path.join(root, 'extension'), folder, {recursive: true});
for (const name of DOCUMENTS) fs.copyFileSync(path.join(root, name), path.join(folder, name));
fs.copyFileSync(component, path.join(folder, 'extension.wasm'));
const output = path.join(dist, `${manifest.id}-${manifest.version}-any.loogext`);
pack(folder, manifest.id, output);
console.log(`Wrote ${path.relative(root, output)}`);
