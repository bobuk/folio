// Prepares the browsers of the tests, Chromium and WebKit, and says in JSON how to start them:
//   node scripts/browsers.mjs [--packages FOLDER_WITH_PLAYWRIGHT] [--libraries FOLDER]
// Playwright downloads the browsers once for a user. WebKit on Linux needs libraries of the
// system; where they are missing and apt is there, they are unpacked into the folder, with no
// root and with nothing installed. A browser that does not start is an error, never a skip.
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';

const option = (name, other) => {
  const at = process.argv.indexOf(name);
  return resolve(at < 0 ? other : process.argv[at + 1]);
};
const packages = option('--packages', '.');
const libraries = option('--libraries', 'node_modules/.browser-libraries');
const engines = createRequire(`${packages}/`)('playwright-core');
const cli = join(packages, 'node_modules/playwright-core/cli.js');
const say = (words) => console.error(words);

function run(command, args, options = {}) {
  const r = spawnSync(command, args, { encoding: 'utf8', maxBuffer: 1 << 26, ...options });
  if (r.status !== 0) throw new Error(`${command} ${args.slice(0, 4).join(' ')}: ${r.error ?? r.stderr}`);
  return r.stdout + r.stderr;
}

async function starts(name, how) {
  const browser = await engines[name].launch({ timeout: 30_000, ...how });
  const page = await browser.newPage();
  await page.setContent('<p>ready</p>');
  await browser.close();
}

/** The libraries of WebKit from the packages of this system, and a program that uses them. */
function unpack() {
  const start = join(libraries, 'webkit.sh');
  if (existsSync(start)) return start;
  say('WebKit: unpacking the libraries it needs');
  // It ends with 1 when something is missing, which is why we are here.
  const listed = spawnSync('node', [cli, 'install-deps', '--dry-run', 'webkit'], { encoding: 'utf8' }).stdout;
  const names = [...listed.matchAll(/^ {2}([a-z0-9][a-z0-9.+-]+)$/gm)].map((m) => m[1]);
  if (names.length === 0) throw new Error(`no list of packages: ${listed.slice(0, 500)}`);
  const work = `${libraries}.${process.pid}`;
  mkdirSync(join(work, 'debs'), { recursive: true });
  run('apt-get', ['download', ...names], { cwd: join(work, 'debs') });
  for (const deb of readdirSync(join(work, 'debs'))) run('dpkg-deb', ['-x', join(work, 'debs', deb), join(work, 'root')]);
  rmSync(join(work, 'debs'), { recursive: true });
  const triple = run('dpkg', ['--print-architecture']).trim() === 'arm64' ? 'aarch64-linux-gnu' : 'x86_64-linux-gnu';
  const root = join(libraries, 'root');
  const lib = join(root, 'usr/lib', triple);
  const webkit = join(dirname(engines.webkit.executablePath()), 'minibrowser-wpe');
  writeFileSync(join(work, 'webkit.sh'), `#!/bin/sh
export LD_LIBRARY_PATH="${webkit}/lib:${webkit}/sys/lib:${lib}"
export WEBKIT_EXEC_PATH="${webkit}/bin" WEBKIT_INJECTED_BUNDLE_PATH="${webkit}/lib"
export __EGL_VENDOR_LIBRARY_DIRS="${root}/usr/share/glvnd/egl_vendor.d"
export GST_PLUGIN_SYSTEM_PATH="${lib}/gstreamer-1.0" GST_REGISTRY="${libraries}/gstreamer.bin"
exec "${webkit}/bin/MiniBrowser" "$@"
`);
  chmodSync(join(work, 'webkit.sh'), 0o755);
  mkdirSync(dirname(libraries), { recursive: true });
  renameSync(work, libraries);
  return start;
}

async function ready(name) {
  const errors = [];
  const fits = async (how) => {
    try {
      await starts(name, how);
      return true;
    } catch (e) {
      errors.push(String(e.message));
      return false;
    }
  };
  if (await fits({})) return {};
  if (/Executable doesn't exist/.test(errors.at(-1))) {
    say(`${name}: downloading it`);
    const what = name === 'chromium' ? 'chromium-headless-shell' : name;
    // Another version of Playwright may use the browsers that are there.
    run('node', [cli, 'install', what], { env: { ...process.env, PLAYWRIGHT_SKIP_BROWSER_GC: '1' } });
    if (await fits({})) return {};
  }
  if (name === 'webkit' && process.platform === 'linux' && existsSync('/usr/bin/apt-get')) {
    const how = { executablePath: unpack() };
    if (await fits(how)) return how;
  }
  throw new Error(`${name} does not start, and these tests need it:\n${errors.join('\n')}`);
}

const { version } = JSON.parse(readFileSync(join(packages, 'node_modules/playwright-core/package.json'), 'utf8'));
const out = { version, chromium: await ready('chromium'), webkit: await ready('webkit') };
console.log(JSON.stringify(out));
