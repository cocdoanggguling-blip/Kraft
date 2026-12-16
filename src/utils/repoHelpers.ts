export type RepoCategory =
  | 'all'
  | 'rust-core'
  | 'rust-jni'
  | 'rust-glfw'
  | 'android'
  | 'ci'
  | 'config';

export interface RepoFileEntry {
  path: string;
  name: string;
  category: Exclude<RepoCategory, 'all'>;
  sizeBytes: number;
  lines: number;
}

export interface TouchButtonPreset {
  id: string;
  label: string;
  x: number;
  y: number;
  width: number;
  shape: 'circle' | 'rounded_rect';
  keycode: number;
  toggleable: boolean;
}

export function validateMinecraftUsername(username: string): string | null {
  const trimmed = username.trim();
  if (trimmed.length < 3 || trimmed.length > 16) {
    return 'Username must be between 3 and 16 characters.';
  }
  if (!/^[A-Za-z0-9_]+$/.test(trimmed)) {
    return 'Only ASCII letters, numbers, and underscores are allowed.';
  }
  return null;
}

/**
 * Pure TypeScript MD5 implementation matching `crates/kraftr-core/src/auth.rs`
 * for `UUID.nameUUIDFromBytes("OfflinePlayer:" + username)` (RFC 4122 Version 3).
 */
export function computeOfflineUuidV3(username: string): string {
  const input = new TextEncoder().encode(`OfflinePlayer:${username.trim()}`);
  const hash = md5Bytes(input);
  hash[6] = (hash[6] & 0x0f) | 0x30;
  hash[8] = (hash[8] & 0x3f) | 0x80;
  const hex = Array.from(hash, (b) => b.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20, 32)}`;
}

function md5Bytes(data: Uint8Array): Uint8Array {
  const origLenBits = data.length * 8;
  const paddedLen = Math.ceil((data.length + 9) / 64) * 64;
  const buf = new Uint8Array(paddedLen);
  buf.set(data);
  buf[data.length] = 0x80;
  const view = new DataView(buf.buffer);
  view.setUint32(paddedLen - 8, origLenBits >>> 0, true);
  view.setUint32(paddedLen - 4, Math.floor(origLenBits / 0x100000000), true);

  let a0 = 0x67452301;
  let b0 = 0xefcdab89;
  let c0 = 0x98badcfe;
  let d0 = 0x10325476;

  const s = [
    7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
    5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
    4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
    6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
  ];
  const K = new Uint32Array(64);
  for (let i = 0; i < 64; i++) {
    K[i] = Math.floor(Math.abs(Math.sin(i + 1)) * 0x100000000) >>> 0;
  }

  for (let offset = 0; offset < paddedLen; offset += 64) {
    const M = new Uint32Array(16);
    for (let j = 0; j < 16; j++) {
      M[j] = view.getUint32(offset + j * 4, true);
    }
    let A = a0;
    let B = b0;
    let C = c0;
    let D = d0;
    for (let i = 0; i < 64; i++) {
      let f = 0;
      let g = 0;
      if (i < 16) {
        f = (B & C) | (~B & D);
        g = i;
      } else if (i < 32) {
        f = (D & B) | (~D & C);
        g = (5 * i + 1) % 16;
      } else if (i < 48) {
        f = B ^ C ^ D;
        g = (3 * i + 5) % 16;
      } else {
        f = C ^ (B | ~D);
        g = (7 * i) % 16;
      }
      const temp = D;
      D = C;
      C = B;
      const sum = (A + f + K[i] + M[g]) >>> 0;
      const rot = ((sum << s[i]) | (sum >>> (32 - s[i]))) >>> 0;
      B = (B + rot) >>> 0;
      A = temp;
    }
    a0 = (a0 + A) >>> 0;
    b0 = (b0 + B) >>> 0;
    c0 = (c0 + C) >>> 0;
    d0 = (d0 + D) >>> 0;
  }

  const out = new Uint8Array(16);
  const outView = new DataView(out.buffer);
  outView.setUint32(0, a0, true);
  outView.setUint32(4, b0, true);
  outView.setUint32(8, c0, true);
  outView.setUint32(12, d0, true);
  return out;
}

export function filterRepoFiles(
  files: RepoFileEntry[],
  category: RepoCategory,
  query: string,
): RepoFileEntry[] {
  const q = query.trim().toLowerCase();
  return files.filter((f) => {
    const catOk = category === 'all' || f.category === category;
    const queryOk = q.length === 0 || f.path.toLowerCase().includes(q);
    return catOk && queryOk;
  });
}

export function getTouchPresetButtons(preset: 'default' | 'pvp_claw'): TouchButtonPreset[] {
  const base: TouchButtonPreset[] = [
    { id: 'jump', label: 'JUMP', x: 0.87, y: 0.76, width: 0.11, shape: 'circle', keycode: 32, toggleable: false },
    { id: 'sneak', label: 'SNEAK', x: 0.87, y: 0.56, width: 0.085, shape: 'circle', keycode: 340, toggleable: true },
    { id: 'sprint', label: 'RUN', x: 0.14, y: 0.48, width: 0.08, shape: 'rounded_rect', keycode: 341, toggleable: true },
    { id: 'atk', label: 'ATK', x: 0.74, y: 0.68, width: 0.1, shape: 'circle', keycode: -1, toggleable: false },
    { id: 'use', label: 'USE', x: 0.74, y: 0.48, width: 0.1, shape: 'circle', keycode: -2, toggleable: false },
    { id: 'inv', label: 'INV', x: 0.65, y: 0.88, width: 0.075, shape: 'rounded_rect', keycode: 69, toggleable: false },
    { id: 'chat', label: 'CHAT', x: 0.08, y: 0.1, width: 0.07, shape: 'rounded_rect', keycode: 84, toggleable: false },
    { id: 'esc', label: 'ESC', x: 0.93, y: 0.1, width: 0.07, shape: 'rounded_rect', keycode: 256, toggleable: false },
  ];

  if (preset === 'pvp_claw') {
    return base.map((b) => {
      if (b.id === 'atk') return { ...b, x: 0.83, y: 0.26, width: 0.12 };
      if (b.id === 'use') return { ...b, x: 0.71, y: 0.26 };
      return b;
    });
  }
  return base;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(2)} MB`;
}
