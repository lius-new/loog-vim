// Writes a .loogext: a gzip-compressed tar whose one root folder is the extension id.
// The same files always give the same bytes.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

function header(name, size, type) {
  if (Buffer.byteLength(name) > 100) throw new Error(`the path is too long for the package: ${name}`);
  const block = Buffer.alloc(512);
  const octal = (value, at, length) => block.write(value.toString(8).padStart(length - 1, '0') + '\0', at);
  block.write(name, 0);
  octal(type === '5' ? 0o755 : 0o644, 100, 8);
  octal(0, 108, 8);
  octal(0, 116, 8);
  octal(size, 124, 12);
  octal(0, 136, 12);
  block.write(type, 156);
  block.write('ustar\0' + '00', 257);
  // The checksum counts its own field as spaces.
  block.fill(' ', 148, 156);
  const sum = block.reduce((total, byte) => total + byte, 0);
  block.write(sum.toString(8).padStart(6, '0') + '\0 ', 148);
  return block;
}

export function pack(folder, id, output) {
  const names = fs.readdirSync(folder, {recursive: true, withFileTypes: true}).filter(entry => entry.isFile())
    .map(entry => path.relative(folder, path.join(entry.parentPath, entry.name)).split(path.sep).join('/')).sort();
  const blocks = [header(`${id}/`, 0, '5')];
  for (const name of names) {
    const data = fs.readFileSync(path.join(folder, name));
    blocks.push(header(`${id}/${name}`, data.length, '0'), data, Buffer.alloc((512 - (data.length % 512)) % 512));
  }
  blocks.push(Buffer.alloc(1024));
  fs.writeFileSync(output, zlib.gzipSync(Buffer.concat(blocks), {level: 9}));
}
