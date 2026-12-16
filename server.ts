import express from 'express';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createServer as createViteServer } from 'vite';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PORT = 3000;

interface RepoFileEntry {
  path: string;
  name: string;
  category: 'rust-core' | 'rust-jni' | 'rust-glfw' | 'android' | 'ci' | 'config';
  sizeBytes: number;
  lines: number;
}

const INCLUDED_ROOTS = [
  'Cargo.toml',
  'rust-toolchain.toml',
  'README.md',
  'crates',
  'android',
  '.github',
];

function classifyPath(relPath: string): RepoFileEntry['category'] {
  if (relPath.startsWith('crates/kraftr-core/')) return 'rust-core';
  if (relPath.startsWith('crates/kraftr-jni/')) return 'rust-jni';
  if (relPath.startsWith('crates/kraftr-glfw/')) return 'rust-glfw';
  if (relPath.startsWith('android/')) return 'android';
  if (relPath.startsWith('.github/')) return 'ci';
  return 'config';
}

function collectRepoFiles(): RepoFileEntry[] {
  const results: RepoFileEntry[] = [];

  function walk(absPath: string, relPath: string) {
    if (!fs.existsSync(absPath)) return;
    const stat = fs.statSync(absPath);
    if (stat.isDirectory()) {
      const entries = fs.readdirSync(absPath).sort();
      for (const entry of entries) {
        if (entry === 'target' || entry === 'build' || entry === '.gradle') continue;
        walk(path.join(absPath, entry), `${relPath}/${entry}`);
      }
    } else if (stat.isFile()) {
      const content = fs.readFileSync(absPath, 'utf8');
      results.push({
        path: relPath,
        name: path.basename(relPath),
        category: classifyPath(relPath),
        sizeBytes: stat.size,
        lines: content.split('\n').length,
      });
    }
  }

  for (const rootItem of INCLUDED_ROOTS) {
    walk(path.join(__dirname, rootItem), rootItem);
  }

  return results;
}

function isSafeRepoPath(relPath: string): string | null {
  if (!relPath || relPath.includes('\0')) return null;
  const normalized = path.posix.normalize(relPath).replace(/^\/+/, '');
  const allowed = INCLUDED_ROOTS.some(
    (root) => normalized === root || normalized.startsWith(`${root}/`),
  );
  if (!allowed) return null;
  const resolved = path.resolve(__dirname, normalized);
  if (!resolved.startsWith(__dirname + path.sep)) return null;
  if (!fs.existsSync(resolved) || !fs.statSync(resolved).isFile()) return null;
  return resolved;
}

async function startServer() {
  const app = express();
  app.disable('x-powered-by');

  app.get('/api/repo/tree', (_req, res) => {
    const files = collectRepoFiles();
    const totalLines = files.reduce((acc, f) => acc + f.lines, 0);
    const totalBytes = files.reduce((acc, f) => acc + f.sizeBytes, 0);
    res.json({
      projectName: 'Kraftr Native Android Launcher',
      packageId: 'com.kraftr.launcher',
      fileCount: files.length,
      totalLines,
      totalBytes,
      files,
    });
  });

  app.get('/api/repo/file', (req, res) => {
    const rel = typeof req.query.path === 'string' ? req.query.path : '';
    const resolved = isSafeRepoPath(rel);
    if (!resolved) {
      res.status(404).json({ error: 'File not found in native Rust/Android repository.' });
      return;
    }
    const content = fs.readFileSync(resolved, 'utf8');
    res.json({
      path: rel,
      content,
      lines: content.split('\n').length,
      sizeBytes: Buffer.byteLength(content, 'utf8'),
    });
  });

  if (process.env.NODE_ENV === 'production') {
    const distDir = path.join(__dirname, 'dist');
    app.use(express.static(distDir));
    app.get('*', (_req, res) => {
      res.sendFile(path.join(distDir, 'index.html'));
    });
  } else {
    const vite = await createViteServer({
      server: { middlewareMode: true },
      appType: 'spa',
    });
    app.use(vite.middlewares);
  }

  app.listen(PORT, '0.0.0.0', () => {
    console.log(`Kraftr workspace inspector listening on http://0.0.0.0:${PORT}`);
  });
}

startServer().catch((err) => {
  console.error('Failed to start server:', err);
  process.exit(1);
});
