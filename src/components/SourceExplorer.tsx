import { useState } from 'react';
import { Check, Copy, Search } from 'lucide-react';
import {
  filterRepoFiles,
  formatBytes,
  type RepoCategory,
  type RepoFileEntry,
} from '../utils/repoHelpers';

interface SourceExplorerProps {
  files: RepoFileEntry[];
  selectedPath: string;
  fileContent: string;
  fileLoading: boolean;
  fileError: string | null;
  onSelectFile: (path: string) => void;
}

const CATEGORY_OPTIONS: { id: RepoCategory; label: string }[] = [
  { id: 'all', label: 'All' },
  { id: 'rust-core', label: 'Rust Core' },
  { id: 'rust-jni', label: 'JNI Bridge' },
  { id: 'rust-glfw', label: 'Rust GLFW' },
  { id: 'android', label: 'Android' },
  { id: 'ci', label: 'GitHub CI' },
];

export function SourceExplorer({
  files,
  selectedPath,
  fileContent,
  fileLoading,
  fileError,
  onSelectFile,
}: SourceExplorerProps) {
  const [category, setCategory] = useState<RepoCategory>('all');
  const [query, setQuery] = useState('');
  const [copied, setCopied] = useState(false);

  const visibleFiles = filterRepoFiles(files, category, query);
  const activeEntry = files.find((f) => f.path === selectedPath);
  const codeLines = fileContent ? fileContent.split('\n') : [];

  const handleCopy = async () => {
    if (!fileContent) return;
    try {
      await navigator.clipboard.writeText(fileContent);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard may be unavailable in restricted contexts.
    }
  };

  return (
    <section className="grid grid-cols-1 lg:grid-cols-12 gap-6 items-start">
      <aside className="lg:col-span-4 border border-slate-800 rounded-xl bg-slate-900/60 overflow-hidden">
        <div className="p-4 border-b border-slate-800 space-y-3">
          <div className="relative">
            <Search
              className="w-4 h-4 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none"
              aria-hidden="true"
            />
            <label htmlFor="repo-file-search" className="sr-only">
              Search repository files
            </label>
            <input
              id="repo-file-search"
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Filter path (e.g. launch, jni, gradle)"
              className="w-full bg-slate-950 border border-slate-800 rounded-lg pl-9 pr-3 py-2 text-sm text-slate-100 placeholder:text-slate-500 focus:outline-none focus:border-emerald-500"
            />
          </div>

          <div className="grid grid-cols-3 gap-1 p-1 bg-slate-950 rounded-lg border border-slate-800/80">
            {CATEGORY_OPTIONS.map((opt) => {
              const active = category === opt.id;
              return (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => setCategory(opt.id)}
                  className={`px-2 py-1.5 text-xs font-medium rounded-md transition-colors whitespace-nowrap shrink-0 text-center ${
                    active
                      ? 'bg-emerald-600 text-white'
                      : 'text-slate-400 hover:text-slate-100'
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="max-h-[620px] overflow-y-auto divide-y divide-slate-800/60">
          {visibleFiles.length === 0 ? (
            <div className="p-6 text-sm text-slate-400">
              No matching files in the current filter.
            </div>
          ) : (
            visibleFiles.map((file) => {
              const active = file.path === selectedPath;
              return (
                <button
                  key={file.path}
                  type="button"
                  onClick={() => onSelectFile(file.path)}
                  className={`w-full text-left px-4 py-2.5 flex items-center justify-between gap-3 transition-colors ${
                    active
                      ? 'bg-emerald-950/50 text-emerald-300'
                      : 'hover:bg-slate-800/50 text-slate-300'
                  }`}
                >
                  <span className="font-mono text-xs truncate">{file.path}</span>
                  <span className="font-mono text-xs text-slate-500 shrink-0 tabular-nums">
                    {file.lines}L
                  </span>
                </button>
              );
            })
          )}
        </div>
      </aside>

      <div className="lg:col-span-8 border border-slate-800 rounded-xl bg-slate-900/60 overflow-hidden">
        <div className="px-4 py-3 border-b border-slate-800 flex items-center justify-between gap-4">
          <div className="min-w-0">
            <h2 className="font-mono text-sm font-medium text-slate-100 truncate">
              {selectedPath || 'Select a file'}
            </h2>
            {activeEntry && (
              <p className="text-xs text-slate-400 mt-0.5 tabular-nums">
                {activeEntry.lines} lines · {formatBytes(activeEntry.sizeBytes)}
              </p>
            )}
          </div>
          <button
            type="button"
            onClick={handleCopy}
            disabled={!fileContent}
            aria-label="Copy source file contents"
            className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-medium rounded-lg border border-slate-700 bg-slate-950 text-slate-200 hover:border-emerald-500 disabled:opacity-40 whitespace-nowrap shrink-0"
          >
            {copied ? (
              <>
                <Check className="w-3.5 h-3.5 text-emerald-400" aria-hidden="true" />
                Copied
              </>
            ) : (
              <>
                <Copy className="w-3.5 h-3.5" aria-hidden="true" />
                Copy Source
              </>
            )}
          </button>
        </div>

        <div className="max-h-[650px] overflow-auto bg-[#080b11]">
          {fileLoading ? (
            <div className="p-6 text-sm text-slate-400">Loading source file...</div>
          ) : fileError ? (
            <div className="p-6 text-sm text-rose-400">{fileError}</div>
          ) : (
            <table className="w-full border-collapse text-xs font-mono leading-relaxed">
              <tbody>
                {codeLines.map((line, idx) => (
                  <tr key={idx} className="hover:bg-slate-900/50">
                    <td className="select-none text-right pr-4 pl-4 py-0.5 text-slate-600 w-12 align-top tabular-nums">
                      {idx + 1}
                    </td>
                    <td className="pr-4 py-0.5 text-slate-200 whitespace-pre">
                      {line || ' '}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </section>
  );
}
