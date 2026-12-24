// Builds the page into a folder that any static server can give:
//   node scripts/build.mjs [--out dist]
// Everything is bundled: the page loads nothing from another place.
import { createHash } from 'node:crypto';
import { cp, mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'esbuild';

const web = join(dirname(fileURLToPath(import.meta.url)), '..');
const at = process.argv.indexOf('--out');
const out = resolve(at < 0 ? join(web, 'dist') : process.argv[at + 1]);
/** What a folder of an earlier build may have: anything else is not ours to remove. */
const OURS = new Set(['index.html', 'app.js', 'style.css', 'sw.js', 'about.json',
  ...await readdir(join(web, 'public'))]);

await mkdir(out, { recursive: true });
const strange = (await readdir(out)).filter((name) => !OURS.has(name));
if (strange.length > 0) {
  console.error(`${out} has files of something else (${strange.join(', ')}): name an empty folder`);
  process.exit(1);
}
await Promise.all([...OURS].map((name) => rm(join(out, name), { force: true, recursive: true })));

const common = {
  absWorkingDir: web, bundle: true, minify: true, target: ['es2022', 'safari16.4'], logLevel: 'warning',
  legalComments: 'none',
};
const made = await build({
  ...common, entryPoints: ['src/app.ts'], outfile: join(out, 'app.js'), format: 'esm', metafile: true,
});
await build({ ...common, entryPoints: ['src/style.css'], outfile: join(out, 'style.css') });
await cp(join(web, 'public'), out, { recursive: true });
await cp(join(web, 'index.html'), join(out, 'index.html'));

// The worker keeps exactly these files, and a page with other bytes is another version.
const files = (await readdir(out)).filter((name) => name !== 'sw.js' && name !== 'about.json').sort();
const sum = createHash('sha256');
for (const name of files) sum.update(name).update(await readFile(join(out, name)));
const version = sum.digest('hex').slice(0, 16);
const assets = files.map((name) => (name === 'index.html' ? '/' : `/${name}`));
await build({
  ...common, entryPoints: ['src/sw.ts'], outfile: join(out, 'sw.js'), format: 'iife',
  define: { __VERSION__: JSON.stringify(version), __ASSETS__: JSON.stringify(assets) },
});

const lock = JSON.parse(await readFile(join(web, 'package-lock.json'), 'utf8'));
const packages = new Set(Object.keys(made.metafile.inputs)
  .map((path) => path.match(/.*node_modules\/((?:@[^/]+\/)?[^/]+)\//)?.[1]).filter(Boolean));
const about = {
  version,
  blindrelay: lock.packages['node_modules/blindrelay'].resolved.split('#')[1],
  packages: Object.fromEntries([...packages].sort().map((name) => {
    const { version: v, license } = lock.packages[`node_modules/${name}`];
    return [name, { version: v, license }];
  })),
};
await writeFile(join(out, 'about.json'), `${JSON.stringify(about, null, 1)}\n`);
console.log(`built ${out}: version ${version}, blindrelay ${about.blindrelay}`);
