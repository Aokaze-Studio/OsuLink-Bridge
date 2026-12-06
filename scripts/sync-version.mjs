import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const read = (relativePath) => fs.readFileSync(path.join(root, relativePath), 'utf8');
const write = (relativePath, content) => fs.writeFileSync(path.join(root, relativePath), content);
const packageJson = JSON.parse(read('package.json'));
const version = packageJson.version;

if (!/^\d+\.\d+\.\d+$/.test(version || '')) {
  throw new Error(`Versi package.json harus format A.B.C (dapat ${version}).`);
}

const cargoPath = 'src-tauri/Cargo.toml';
const cargo = read(cargoPath);
const cargoVersion = cargo.match(/^(version\s*=\s*)"[^"]+"/m);
if (!cargoVersion) {
  throw new Error(`Deklarasi versi package tidak ditemukan di ${cargoPath}.`);
}
write(cargoPath, cargo.replace(cargoVersion[0], `${cargoVersion[1]}"${version}"`));

const updateJson = (relativePath, update) => {
  const data = JSON.parse(read(relativePath));
  update(data);
  write(relativePath, `${JSON.stringify(data, null, 2)}\n`);
};

const tauriConfigText = read('src-tauri/tauri.conf.json');
const tauriConfig = JSON.parse(tauriConfigText);
if (typeof tauriConfig.version !== 'string') {
  throw new Error('Field version tidak ditemukan di src-tauri/tauri.conf.json.');
}
write(
  'src-tauri/tauri.conf.json',
  tauriConfigText.replace(/("version"\s*:\s*")[^"]+/, `$1${version}`),
);

updateJson('package-lock.json', (lock) => {
  lock.version = version;
  if (!lock.packages?.['']) {
    throw new Error('package-lock.json tidak memiliki packages[""] metadata.');
  }
  lock.packages[''].version = version;
});

updateJson('src/assets/doc/license.json', (licenses) => {
  const project = licenses.find((entry) => entry.name.startsWith('OsuLink Bridge '));
  if (!project) {
    throw new Error('Metadata lisensi OsuLink Bridge tidak ditemukan.');
  }
  project.name = `OsuLink Bridge ${version}`;
});

const updateText = (relativePath, pattern, replacement, description) => {
  const text = read(relativePath);
  if (!pattern.test(text)) {
    throw new Error(`${description} tidak ditemukan di ${relativePath}.`);
  }
  write(relativePath, text.replace(pattern, replacement));
};

updateText(
  'licenses.html',
  /(\\?"name\\?"\s*:\s*\\?"OsuLink Bridge )\d+\.\d+\.\d+(\\?")/,
  `$1${version}$2`,
  'Label lisensi OsuLink Bridge',
);
updateText(
  'THIRD_PARTY_LICENSES.md',
  /(\*\*OsuLink Bridge )\d+\.\d+\.\d+(\*\*)/,
  `$1${version}$2`,
  'Atribusi proyek OsuLink Bridge',
);

console.log(`Metadata versi diselaraskan ke ${version}.`);