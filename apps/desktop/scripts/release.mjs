// Lightweight release metadata checks (Node builtins only, no dependencies).
//
// Usage:
//   node scripts/release.mjs check     Validate versions, CHANGELOG.md,
//                                        ROADMAP.md and progress.svg.
//   node scripts/release.mjs progress  Regenerate public/progress.svg
//                                        from ROADMAP.md checkboxes.
//
// Paths are resolved relative to this file, so it works from the repo
// root (`npm --prefix apps/desktop run build`), from apps/desktop, and
// on Windows. File contents are normalised to LF before parsing, so
// CRLF files are accepted.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const desktopDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = path.resolve(desktopDir, '..', '..');

const cargoToml = path.join(repoRoot, 'Cargo.toml');
const changelogPath = path.join(repoRoot, 'CHANGELOG.md');
const roadmapPath = path.join(repoRoot, 'ROADMAP.md');
const packageJsonPath = path.join(desktopDir, 'package.json');
const packageLockPath = path.join(desktopDir, 'package-lock.json');
const tauriConfPath = path.join(desktopDir, 'src-tauri', 'tauri.conf.json');
const progressPath = path.join(desktopDir, 'public', 'progress.svg');

function readText(file) {
  if (!existsSync(file)) return null;
  return readFileSync(file, 'utf8').replace(/\r\n?/g, '\n');
}

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function formatNumber(value) {
  return String(parseFloat(value.toFixed(2)));
}

// --- Roadmap progress -------------------------------------------------

function readRoadmap() {
  const text = readText(roadmapPath);
  if (text === null) return { error: `missing ROADMAP.md (expected at ${roadmapPath})` };

  let checked = 0;
  let total = 0;
  for (const line of text.split('\n')) {
    const match = line.match(/^\s*-\s+\[([ xX])\]\s+\S/);
    if (!match) continue;
    total += 1;
    if (match[1] === 'x' || match[1] === 'X') checked += 1;
  }
  if (total === 0) return { error: 'ROADMAP.md contains no milestone checklist (- [x] ... / - [ ] ...)' };
  return { checked, total };
}

function buildProgressSvg(checked, total) {
  const percent = Math.round((checked / total) * 100);
  const barWidth = 250;
  const fillWidth = formatNumber((barWidth * checked) / total);
  // Both labels are light-on-dark, so place them on a single solid dark
  // rounded backdrop. That keeps them readable on GitHub's white/light
  // page background as well as on its dark background, where the light
  // text already contrasted. The backdrop spans the label area
  // (x=254..400) with 8px padding around the texts at x=262 and x=392.
  return [
    '<svg xmlns="http://www.w3.org/2000/svg" width="400" height="32" viewBox="0 0 400 32" role="img" aria-labelledby="progress-title">',
    `  <title id="progress-title">Roadmap progress: ${checked} of ${total} milestones complete (${percent}%)</title>`,
    `  <rect x="0" y="11" width="${barWidth}" height="10" rx="5" fill="#334155"/>`,
    `  <rect x="0" y="11" width="${fillWidth}" height="10" rx="5" fill="#2dd4bf"/>`,
    '  <rect x="254" y="3" width="146" height="26" rx="8" fill="#0f172a"/>',
    `  <text x="262" y="21" font-family="system-ui, sans-serif" font-size="13" font-weight="600" fill="#e2e8f0">${checked} / ${total}</text>`,
    `  <text x="392" y="21" text-anchor="end" font-family="system-ui, sans-serif" font-size="13" font-weight="600" fill="#5eead4">${percent}%</text>`,
    '</svg>',
    '',
  ].join('\n');
}

function runProgress() {
  const roadmap = readRoadmap();
  if (roadmap.error) {
    console.error(`release progress failed: ${roadmap.error}`);
    process.exit(1);
  }
  mkdirSync(path.dirname(progressPath), { recursive: true });
  writeFileSync(progressPath, buildProgressSvg(roadmap.checked, roadmap.total));
  const percent = Math.round((roadmap.checked / roadmap.total) * 100);
  console.log(`wrote ${path.relative(desktopDir, progressPath)} (${roadmap.checked} / ${roadmap.total}, ${percent}%)`);
}

// --- Release check ------------------------------------------------------

function cargoVersion(text) {
  const match = text?.match(/\[workspace\.package\][\s\S]*?^\s*version\s*=\s*"([^"]+)"/m);
  return match ? match[1] : null;
}

function readJson(file, label, errors) {
  const text = readText(file);
  if (text === null) {
    errors.push(`missing ${label}`);
    return null;
  }
  try {
    return JSON.parse(text);
  } catch {
    errors.push(`${label} is not valid JSON`);
    return null;
  }
}

function jsonVersion(data, label, errors, pick = (parsed) => parsed?.version) {
  const version = pick(data);
  if (typeof version !== 'string' || version === '') {
    errors.push(`${label} has no version`);
    return null;
  }
  return version;
}

function checkChangelog(version, errors) {
  const text = readText(changelogPath);
  if (text === null) {
    errors.push(`missing CHANGELOG.md (expected at ${changelogPath})`);
    return;
  }
  const heading = new RegExp(`^##\\s+${escapeRegExp(version)}\\s+·\\s+\\d{4}-\\d{2}-\\d{2}\\s*$`);
  const lines = text.split('\n');
  const sections = lines
    .map((line, index) => (heading.test(line) ? index : -1))
    .filter((index) => index >= 0);

  if (sections.length === 0) {
    errors.push(`CHANGELOG.md has no section for version ${version} (expected a heading like "## ${version} · YYYY-MM-DD")`);
    return;
  }
  if (sections.length > 1) {
    errors.push(`CHANGELOG.md has ${sections.length} duplicate sections for version ${version}`);
    return;
  }

  const bullets = [];
  for (let i = sections[0] + 1; i < lines.length; i += 1) {
    if (/^#{1,6}\s/.test(lines[i])) break;
    if (/^\s*-\s+\S/.test(lines[i])) bullets.push(lines[i]);
  }
  if (bullets.length === 0) {
    errors.push(`CHANGELOG.md section for version ${version} is empty (expected at least one "- " bullet)`);
  }
}

function runCheck() {
  const errors = [];

  const packageJson = readJson(packageJsonPath, 'package.json', errors);
  const packageLock = readJson(packageLockPath, 'package-lock.json', errors);
  const tauriConf = readJson(tauriConfPath, 'src-tauri/tauri.conf.json', errors);
  const versions = {
    'Cargo.toml [workspace.package]': cargoVersion(readText(cargoToml)),
    'package.json': packageJson ? jsonVersion(packageJson, 'package.json', errors) : null,
    'package-lock.json (root)': packageLock ? jsonVersion(packageLock, 'package-lock.json', errors) : null,
    "package-lock.json (packages[''])": packageLock
      ? jsonVersion(packageLock, "package-lock.json packages['']", errors, (data) => data?.packages?.['']?.version)
      : null,
    'tauri.conf.json': tauriConf ? jsonVersion(tauriConf, 'src-tauri/tauri.conf.json', errors) : null,
  };
  if (versions['Cargo.toml [workspace.package]'] === null) {
    errors.push('Cargo.toml has no [workspace.package] version');
  }

  const found = Object.entries(versions).filter(([, version]) => version !== null);
  const distinct = [...new Set(found.map(([, version]) => version))];
  if (distinct.length > 1) {
    const detail = found.map(([label, version]) => `${label}=${version}`).join(', ');
    errors.push(`inconsistent versions: ${detail}`);
  }
  const version = versions['package.json'] ?? versions['Cargo.toml [workspace.package]'];
  if (version) checkChangelog(version, errors);

  const roadmap = readRoadmap();
  if (roadmap.error) {
    errors.push(roadmap.error);
  } else {
    const expected = buildProgressSvg(roadmap.checked, roadmap.total);
    const actual = readText(progressPath);
    if (actual === null) {
      errors.push('missing public/progress.svg — run `npm run progress` in apps/desktop to generate it');
    } else if (actual.replace(/\n*$/, '\n') !== expected) {
      errors.push(
        `public/progress.svg is stale (ROADMAP.md is ${roadmap.checked} / ${roadmap.total}) — run \`npm run progress\` in apps/desktop to regenerate it`,
      );
    }
  }

  if (errors.length > 0) {
    for (const error of errors) console.error(`release check failed: ${error}`);
    process.exit(1);
  }

  const percent = Math.round((roadmap.checked / roadmap.total) * 100);
  console.log(`release check ok: version ${version}, roadmap ${roadmap.checked} / ${roadmap.total} (${percent}%), changelog and progress.svg up to date`);
}

// --- Entry point --------------------------------------------------------

const mode = process.argv[2] ?? 'check';
if (mode === 'progress') {
  runProgress();
} else if (mode === 'check') {
  runCheck();
} else {
  console.error('usage: node scripts/release.mjs <check|progress>');
  process.exit(1);
}
