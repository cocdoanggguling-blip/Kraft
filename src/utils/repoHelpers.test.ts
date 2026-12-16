import test from 'node:test';
import assert from 'node:assert/strict';
import {
  computeOfflineUuidV3,
  filterRepoFiles,
  getTouchPresetButtons,
  validateMinecraftUsername,
  type RepoFileEntry,
} from './repoHelpers';

test('computeOfflineUuidV3 generates deterministic RFC 4122 v3 UUID', () => {
  const steve = computeOfflineUuidV3('Steve');
  assert.equal(steve.length, 36);
  assert.equal(steve[14], '3');
  assert.ok(['8', '9', 'a', 'b'].includes(steve[19]));
  assert.equal(steve, computeOfflineUuidV3('Steve'));
  assert.notEqual(steve, computeOfflineUuidV3('Alex'));
});

test('validateMinecraftUsername enforces 3-16 ASCII alphanumeric or underscore', () => {
  assert.equal(validateMinecraftUsername('Player_01'), null);
  assert.notEqual(validateMinecraftUsername('ab'), null);
  assert.notEqual(validateMinecraftUsername('user name'), null);
});

test('filterRepoFiles filters by category and search query', () => {
  const sample: RepoFileEntry[] = [
    { path: 'crates/kraftr-core/src/auth.rs', name: 'auth.rs', category: 'rust-core', sizeBytes: 1200, lines: 50 },
    { path: 'crates/kraftr-jni/src/lib.rs', name: 'lib.rs', category: 'rust-jni', sizeBytes: 3400, lines: 120 },
    { path: 'crates/kraftr-glfw/src/lib.rs', name: 'lib.rs', category: 'rust-glfw', sizeBytes: 9000, lines: 300 },
    { path: '.github/workflows/android-apk.yml', name: 'android-apk.yml', category: 'ci', sizeBytes: 900, lines: 40 },
  ];
  assert.equal(filterRepoFiles(sample, 'rust-jni', '').length, 1);
  assert.equal(filterRepoFiles(sample, 'rust-glfw', '').length, 1);
  assert.equal(filterRepoFiles(sample, 'all', 'auth').length, 1);
  assert.equal(filterRepoFiles(sample, 'android', '').length, 0);
});

test('pvp_claw preset repositions attack and use controls for claw grip', () => {
  const def = getTouchPresetButtons('default');
  const claw = getTouchPresetButtons('pvp_claw');
  const defAtk = def.find((b) => b.id === 'atk')!;
  const clawAtk = claw.find((b) => b.id === 'atk')!;
  assert.ok(clawAtk.y < defAtk.y);
});
