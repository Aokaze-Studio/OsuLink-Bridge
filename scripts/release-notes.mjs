#!/usr/bin/env node
/*
 * Catatan commit untuk GitHub Release.
 *
 * Mode:
 *   generate --repo owner/repo [--previous-tag TAG] [--previous-commit SHA]
 *            [--since ISO_DATE] [--output FILE] [--hashes FILE]
 *   merge    --base FILE --block FILE [--output FILE]
 *   verify   --body FILE --hashes FILE
 *
 * Blok yang dihasilkan memakai penanda HTML supaya bisa diganti saat workflow
 * dijalankan ulang tanpa menghapus teks rilis yang diedit manual.
 */
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";

const BOT_PATTERN = /(\[bot\]|github-actions|dependabot|renovate)/i;
const BLOCK_PATTERN = /<!-- commit-notes-start -->[\s\S]*?<!-- commit-notes-end -->/;
const FIELD_SEPARATOR = "\x1f";
const LOG_FORMAT = ["%H", "%h", "%s", "%an", "%aI"].join(FIELD_SEPARATOR);

function fail(message) {
  console.error(`::error::${message}`);
  process.exit(1);
}

function parseArgs(argv) {
  const args = {};
  for (let index = 0; index < argv.length; index += 1) {
    const token = argv[index];
    if (!token.startsWith("--")) continue;
    const key = token.slice(2);
    const next = argv[index + 1];
    if (next !== undefined && !next.startsWith("--")) {
      args[key] = next;
      index += 1;
    } else {
      args[key] = "true";
    }
  }
  return args;
}

function git(args) {
  try {
    return execFileSync("git", args, { encoding: "utf8" }).trim();
  } catch (error) {
    const detail = error.stderr ? String(error.stderr).trim() : error.message;
    fail(`git ${args.join(" ")} gagal: ${detail}`);
  }
}

function hasCommit(ref) {
  if (!ref) return false;
  try {
    execFileSync("git", ["rev-parse", "--verify", "--quiet", `${ref}^{commit}`], {
      stdio: "ignore",
    });
    return true;
  } catch {
    return false;
  }
}

function escapeMarkdown(value) {
  return String(value).replace(/([\\`*_[\]<>|])/g, "\\$1");
}

function readRequired(path, label) {
  if (!path) fail(`--${label} wajib diisi.`);
  try {
    return readFileSync(path, "utf8");
  } catch (error) {
    fail(`Tidak bisa membaca ${path}: ${error.message}`);
  }
}

function generate(args) {
  const repo = args.repo || process.env.GITHUB_REPOSITORY;
  if (!repo) fail("--repo owner/repo wajib diisi (atau set GITHUB_REPOSITORY).");

  const output = args.output || "commit-notes.md";
  const hashesFile = args.hashes || "commit-hashes.txt";
  const range = [];

  if (args["previous-commit"] && hasCommit(args["previous-commit"])) {
    range.push(`${args["previous-commit"]}..HEAD`);
  } else if (args["previous-tag"] && hasCommit(args["previous-tag"])) {
    range.push(`${args["previous-tag"]}..HEAD`);
  } else if (args.since) {
    range.push(`--since=${args.since}`);
  }

  const raw = git([
    "log",
    "--no-merges",
    `--pretty=format:${LOG_FORMAT}`,
    ...range,
    "HEAD",
  ]);

  const commits = raw
    ? raw.split("\n").map((line) => {
        const [hash, short, subject, author, date] = line.split(FIELD_SEPARATOR);
        return { hash, short, subject, author, date };
      })
    : [];

  const userCommits = commits.filter(({ author }) => !BOT_PATTERN.test(author));
  const lines = userCommits.map(
    ({ hash, short, subject, author, date }) =>
      `- [\`${short}\`](https://github.com/${repo}/commit/${hash}) — ${escapeMarkdown(subject)} — **${escapeMarkdown(author)}** — ${String(date).slice(0, 10)}`,
  );

  const head = git(["rev-parse", "HEAD"]);
  const checksum = createHash("sha256")
    .update(lines.join("\n"))
    .digest("hex")
    .slice(0, 16);

  const block = `<!-- commit-notes-start -->
## Catatan Commit

${lines.length ? lines.join("\n") : "_Tidak ada commit pengguna baru pada rentang ini._"}

_Catatan commit dibuat dan diverifikasi otomatis oleh \`github-actions[bot]\`._
<!-- commit-notes-head: ${head} -->
<!-- commit-notes-sha256: ${checksum} -->
<!-- commit-notes-end -->
`;

  writeFileSync(output, block);
  writeFileSync(
    hashesFile,
    userCommits.length ? `${userCommits.map(({ hash }) => hash).join("\n")}\n` : "",
  );

  const rangeLabel = range.length ? range.join(" ") : "seluruh riwayat";
  console.log(
    `Catatan commit (${rangeLabel}): ${commits.length} commit, ${userCommits.length} setelah filter bot.`,
  );
}

function merge(args) {
  const basePath = args.base;
  const blockPath = args.block;
  const output = args.output || "release-notes.md";
  const base = readRequired(basePath, "base").trim();
  const block = readRequired(blockPath, "block").trim();

  const merged = BLOCK_PATTERN.test(base)
    ? base.replace(BLOCK_PATTERN, block)
    : `${base || "## Rilis"}\n\n${block}`;

  writeFileSync(output, `${merged.trim()}\n`);
  console.log(`Catatan rilis ditulis ke ${output}.`);
}

function verify(args) {
  const body = readRequired(args.body, "body");
  const hashes = readRequired(args.hashes, "hashes")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);

  if (!body.includes("<!-- commit-notes-start -->") || !body.includes("<!-- commit-notes-end -->")) {
    fail("Blok catatan commit tidak ditemukan di release notes.");
  }

  const missing = hashes.filter((hash) => !body.includes(hash));
  if (missing.length) {
    fail(`Release notes tidak memuat ${missing.length} commit: ${missing.join(", ")}`);
  }

  console.log(`Terverifikasi: ${hashes.length} commit ada di release notes.`);
}

const [mode, ...argv] = process.argv.slice(2);
const args = parseArgs(argv);

if (mode === "generate") {
  generate(args);
} else if (mode === "merge") {
  merge(args);
} else if (mode === "verify") {
  verify(args);
} else {
  fail("Mode harus generate, merge, atau verify.");
}
