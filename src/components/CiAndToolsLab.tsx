import { useState } from 'react';
import {
  computeOfflineUuidV3,
  getTouchPresetButtons,
  validateMinecraftUsername,
} from '../utils/repoHelpers';

interface CiAndToolsLabProps {
  onOpenFile: (path: string) => void;
}

export function CiAndToolsLab({ onOpenFile }: CiAndToolsLabProps) {
  const [username, setUsername] = useState('Steve');
  const [preset, setPreset] = useState<'default' | 'pvp_claw'>('default');

  const usernameError = validateMinecraftUsername(username);
  const offlineUuid = usernameError ? null : computeOfflineUuidV3(username);
  const buttons = getTouchPresetButtons(preset);

  return (
    <div className="space-y-8">
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-6">
        <section className="border border-slate-800 rounded-xl bg-slate-900/60 p-5 space-y-4">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h2 className="text-lg font-semibold text-slate-100">
                Offline Player UUID v3 Calculator
              </h2>
              <p className="text-xs text-slate-400 mt-1">
                Mirrors <span className="font-mono">kraftr-core/src/auth.rs</span> without Microsoft login.
              </p>
            </div>
            <button
              type="button"
              onClick={() => onOpenFile('crates/kraftr-core/src/auth.rs')}
              className="text-xs font-medium text-emerald-400 hover:text-emerald-300 whitespace-nowrap shrink-0"
            >
              View auth.rs
            </button>
          </div>

          <div className="space-y-2">
            <label htmlFor="offline-username" className="block text-xs font-medium text-slate-300">
              Minecraft Offline Username
            </label>
            <input
              id="offline-username"
              type="text"
              value={username}
              onChange={(e) => setUsername(e.target.value)}
              className="w-full bg-slate-950 border border-slate-800 rounded-lg px-3 py-2 text-sm text-slate-100 focus:outline-none focus:border-emerald-500"
              placeholder="Enter 3-16 character username"
            />
            {usernameError ? (
              <p className="text-xs text-rose-400">{usernameError}</p>
            ) : (
              <div className="pt-2 space-y-1">
                <p className="text-xs text-slate-400">Deterministic Offline UUID (RFC 4122 v3)</p>
                <p
                  data-testid="computed-offline-uuid"
                  className="font-mono text-sm text-emerald-400 bg-slate-950 border border-slate-800 rounded-lg px-3 py-2"
                >
                  {offlineUuid}
                </p>
              </div>
            )}
          </div>
        </section>

        <section className="border border-slate-800 rounded-xl bg-slate-900/60 p-5 space-y-4">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h2 className="text-lg font-semibold text-slate-100">
                Touch Control Layout Preview
              </h2>
              <p className="text-xs text-slate-400 mt-1">
                Matches <span className="font-mono">kraftr-core/src/controls.rs</span> and Android overlay Canvas.
              </p>
            </div>
            <div className="flex items-center gap-1 p-1 bg-slate-950 rounded-lg border border-slate-800">
              <button
                type="button"
                onClick={() => setPreset('default')}
                className={`px-2.5 py-1 text-xs font-medium rounded-md whitespace-nowrap shrink-0 ${
                  preset === 'default' ? 'bg-emerald-600 text-white' : 'text-slate-400'
                }`}
              >
                Standard
              </button>
              <button
                type="button"
                onClick={() => setPreset('pvp_claw')}
                className={`px-2.5 py-1 text-xs font-medium rounded-md whitespace-nowrap shrink-0 ${
                  preset === 'pvp_claw' ? 'bg-emerald-600 text-white' : 'text-slate-400'
                }`}
              >
                PvP Claw
              </button>
            </div>
          </div>

          <div
            data-testid="touch-preview-canvas"
            className="relative w-full aspect-video rounded-lg bg-slate-950 border border-slate-800 overflow-hidden"
          >
            <div
              className="absolute rounded-full border-2 border-emerald-500/70 bg-emerald-500/15"
              style={{
                left: '14%',
                top: '72%',
                width: '20%',
                height: '36%',
                transform: 'translate(-50%, -50%)',
              }}
              aria-label="Virtual Joystick"
            />
            {buttons.map((btn) => (
              <div
                key={btn.id}
                className={`absolute flex items-center justify-center border border-slate-500/70 bg-slate-800/80 text-[10px] font-mono text-slate-100 ${
                  btn.shape === 'circle' ? 'rounded-full' : 'rounded-md'
                }`}
                style={{
                  left: `${btn.x * 100}%`,
                  top: `${btn.y * 100}%`,
                  width: `${btn.width * 56}%`,
                  height: `${btn.width * 100}%`,
                  transform: 'translate(-50%, -50%)',
                }}
              >
                {btn.label}
              </div>
            ))}
          </div>
        </section>
      </div>

      <section className="pt-4 border-t border-slate-800 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div>
            <h2 className="text-lg font-semibold text-slate-100">
              GitHub Actions APK Build Pipeline
            </h2>
            <p className="text-xs text-slate-400 mt-1">
              Push this repository to GitHub to build signed debug and release APKs automatically.
            </p>
          </div>
          <button
            type="button"
            onClick={() => onOpenFile('.github/workflows/android-apk.yml')}
            className="px-3 py-2 text-xs font-medium rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white whitespace-nowrap shrink-0"
          >
            Open Workflow YAML
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-4 gap-4 text-sm">
          <div className="border border-slate-800 rounded-xl p-4 bg-slate-900/60">
            <p className="text-xs font-mono text-emerald-400">Step 1</p>
            <p className="font-medium text-slate-100 mt-1">Rust Unit Tests</p>
            <p className="text-xs text-slate-400 mt-1">
              Runs <span className="font-mono">cargo test -p kraftr-core</span> on Ubuntu CI runner.
            </p>
          </div>
          <div className="border border-slate-800 rounded-xl p-4 bg-slate-900/60">
            <p className="text-xs font-mono text-emerald-400">Step 2</p>
            <p className="font-medium text-slate-100 mt-1">Android NDK Cross-Compile</p>
            <p className="text-xs text-slate-400 mt-1">
              Uses <span className="font-mono">cargo-ndk</span> with NDK r27c for arm64-v8a, armeabi-v7a, x86_64.
            </p>
          </div>
          <div className="border border-slate-800 rounded-xl p-4 bg-slate-900/60">
            <p className="text-xs font-mono text-emerald-400">Step 3</p>
            <p className="font-medium text-slate-100 mt-1">Gradle APK Packaging</p>
            <p className="text-xs text-slate-400 mt-1">
              Packages <span className="font-mono">libkraftr_ui.so</span> & <span className="font-mono">libkraftr_jni.so</span> into APK.
            </p>
          </div>
          <div className="border border-slate-800 rounded-xl p-4 bg-slate-900/60">
            <p className="text-xs font-mono text-emerald-400">Step 4</p>
            <p className="font-medium text-slate-100 mt-1">Artifact Upload</p>
            <p className="text-xs text-slate-400 mt-1">
              Publishes installable debug & release APKs under <span className="font-mono">kraftr-android-apks</span>.
            </p>
          </div>
        </div>
      </section>
    </div>
  );
}
