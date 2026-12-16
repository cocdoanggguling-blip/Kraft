import { useEffect, useState } from 'react';
import { ArchitectureView } from './components/ArchitectureView';
import { CiAndToolsLab } from './components/CiAndToolsLab';
import { SourceExplorer } from './components/SourceExplorer';
import { formatBytes, type RepoFileEntry } from './utils/repoHelpers';

type AppTab = 'explorer' | 'architecture' | 'ci-lab';

interface RepoTreeResponse {
  projectName: string;
  packageId: string;
  fileCount: number;
  totalLines: number;
  totalBytes: number;
  files: RepoFileEntry[];
}

export default function App() {
  const [activeTab, setActiveTab] = useState<AppTab>('explorer');
  const [repo, setRepo] = useState<RepoTreeResponse | null>(null);
  const [repoError, setRepoError] = useState<string | null>(null);

  const [selectedPath, setSelectedPath] = useState<string>('crates/kraftr-core/src/launch.rs');
  const [fileContent, setFileContent] = useState<string>('');
  const [fileLoading, setFileLoading] = useState<boolean>(false);
  const [fileError, setFileError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetch('/api/repo/tree')
      .then((res) => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.json();
      })
      .then((data: RepoTreeResponse) => {
        if (!cancelled) {
          setRepo(data);
          if (
            data.files.length > 0 &&
            !data.files.some((f) => f.path === selectedPath)
          ) {
            setSelectedPath(data.files[0].path);
          }
        }
      })
      .catch((err) => {
        if (!cancelled) setRepoError(err.message);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!selectedPath) return;
    let cancelled = false;
    setFileLoading(true);
    setFileError(null);
    fetch(`/api/repo/file?path=${encodeURIComponent(selectedPath)}`)
      .then((res) => {
        if (!res.ok) throw new Error(`Failed to load ${selectedPath}`);
        return res.json();
      })
      .then((data: { content: string }) => {
        if (!cancelled) {
          setFileContent(data.content);
          setFileLoading(false);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setFileError(err.message);
          setFileLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [selectedPath]);

  const openFileInExplorer = (path: string) => {
    setSelectedPath(path);
    setActiveTab('explorer');
  };

  return (
    <div className="min-h-screen bg-[#090d14] text-slate-100">
      <header className="border-b border-slate-800 bg-[#0c111b]">
        <div className="max-w-7xl mx-auto px-4 md:px-6 py-3.5 flex items-center justify-between gap-4 md:gap-8">
          <span className="font-display text-lg font-bold tracking-tight text-slate-100 whitespace-nowrap shrink-0">
            Kraftr
          </span>

          <nav className="flex items-center gap-4 md:gap-6 text-xs md:text-sm font-medium overflow-x-auto">
            <button
              type="button"
              onClick={() => setActiveTab('explorer')}
              className={`transition-colors whitespace-nowrap shrink-0 py-1 ${
                activeTab === 'explorer'
                  ? 'text-emerald-400 underline underline-offset-8'
                  : 'text-slate-400 hover:text-slate-100'
              }`}
            >
              Source Explorer
            </button>
            <button
              type="button"
              onClick={() => setActiveTab('architecture')}
              className={`transition-colors whitespace-nowrap shrink-0 py-1 ${
                activeTab === 'architecture'
                  ? 'text-emerald-400 underline underline-offset-8'
                  : 'text-slate-400 hover:text-slate-100'
              }`}
            >
              Architecture
            </button>
            <button
              type="button"
              onClick={() => setActiveTab('ci-lab')}
              className={`transition-colors whitespace-nowrap shrink-0 py-1 ${
                activeTab === 'ci-lab'
                  ? 'text-emerald-400 underline underline-offset-8'
                  : 'text-slate-400 hover:text-slate-100'
              }`}
            >
              CI & Touch Lab
            </button>
          </nav>

          <button
            type="button"
            onClick={() => openFileInExplorer('.github/workflows/android-apk.yml')}
            className="hidden sm:inline-flex px-4 py-2 text-xs font-semibold rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white transition-colors whitespace-nowrap shrink-0"
          >
            View CI Workflow
          </button>
        </div>
      </header>

      <main className="max-w-7xl mx-auto px-6 py-8 space-y-6">
        <div className="flex flex-col md:flex-row md:items-end justify-between gap-4 border-b border-slate-800/80 pb-6">
          <div className="space-y-1.5">
            <h1 className="font-display text-2xl md:text-3xl font-bold text-slate-100 text-balance">
              Native Rust Minecraft Java Launcher for Android
            </h1>
            <p className="text-sm text-slate-400 max-w-2xl">
              Repository companion for <span className="font-mono text-slate-300">com.kraftr.launcher</span>.
              The Android APK pairs a native Android Material 3 host with the Rust engine (<span className="font-mono">libkraftr_jni.so</span> + <span className="font-mono">libglfw.so</span>) via Android NDK and GitHub Actions, with zero WebView.
            </p>
          </div>

          {repo ? (
            <div className="flex items-center gap-3 text-xs text-slate-400 font-mono tabular-nums shrink-0">
              <span>{repo.fileCount} files</span>
              <span aria-hidden="true">·</span>
              <span>{repo.totalLines.toLocaleString()} lines</span>
              <span aria-hidden="true">·</span>
              <span>{formatBytes(repo.totalBytes)}</span>
            </div>
          ) : repoError ? (
            <div className="text-xs text-rose-400">{repoError}</div>
          ) : (
            <div className="text-xs text-slate-500">Indexing workspace...</div>
          )}
        </div>

        {activeTab === 'explorer' && (
          <SourceExplorer
            files={repo?.files ?? []}
            selectedPath={selectedPath}
            fileContent={fileContent}
            fileLoading={fileLoading}
            fileError={fileError}
            onSelectFile={setSelectedPath}
          />
        )}

        {activeTab === 'architecture' && (
          <ArchitectureView onOpenFile={openFileInExplorer} />
        )}

        {activeTab === 'ci-lab' && (
          <CiAndToolsLab onOpenFile={openFileInExplorer} />
        )}
      </main>
    </div>
  );
}
