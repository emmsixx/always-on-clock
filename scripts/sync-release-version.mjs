import fs from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const rawVersion = process.argv[2] ?? process.env.GITHUB_REF_NAME ?? '';
const version = rawVersion.replace(/^v/, '');
const semverPattern =
  /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*)(?:\.(?:0|[1-9]\d*|\d*[A-Za-z-][0-9A-Za-z-]*))*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;

if (!semverPattern.test(version)) {
  throw new Error(`Expected a semantic version or v-prefixed tag, received: ${rawVersion}`);
}

const writeJsonVersion = (relativePath) => {
  const filePath = path.join(root, relativePath);
  const source = fs.readFileSync(filePath, 'utf8');
  const document = JSON.parse(source);
  document.version = version;
  const newline = source.includes('\r\n') ? '\r\n' : '\n';
  fs.writeFileSync(filePath, `${JSON.stringify(document, null, 2).replaceAll('\n', newline)}${newline}`);
};

writeJsonVersion('package.json');
writeJsonVersion('src-tauri/tauri.conf.json');

const writeRustVersion = (directory, filename, pattern) => {
  const filePath = path.join(root, directory, filename);
  const source = fs.readFileSync(filePath, 'utf8');
  if (!pattern.test(source)) {
    throw new Error(`Could not find the package version in ${directory}/${filename}`);
  }
  fs.writeFileSync(filePath, source.replace(pattern, (_, prefix, suffix) => prefix + version + suffix));
};

for (const directory of ['src-tauri', 'windows']) {
  writeRustVersion(directory, 'Cargo.toml', /^(version = ")[^"\r\n]+("\r?\n)/m);
  writeRustVersion(directory, 'Cargo.lock', /(name = "always-on-clock"\r?\nversion = ")[^"\r\n]+("\r?\n)/);
}

console.log(`Synchronized release version: ${version}`);
