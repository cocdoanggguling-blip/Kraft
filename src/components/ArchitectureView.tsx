interface ArchitectureViewProps {
  onOpenFile: (path: string) => void;
}

const LAYERS = [
  {
    step: '01',
    title: 'Native Android Material 3 Host + KraftrNative JNI',
    file: 'android/app/src/main/kotlin/com/kraftr/launcher/MainActivity.kt',
    summary:
      'Crash-proof native Android AppCompatActivity with zero WebView. Renders Play, Versions, Mods, Controls Editor, Settings, and Logs tabs backed directly by Rust kraftr-core via KraftrNative JNI.',
  },
  {
    step: '02',
    title: 'Rust Core Engine (Manifest, JRE, Loaders, Offline Auth)',
    file: 'crates/kraftr-core/src/launch.rs',
    summary:
      'Computes deterministic offline UUID v3, resolves Mojang Piston v2 + Fabric/Quilt/Forge/NeoForge inheritance, downloads Android OpenJDK 8/17/21 tar.xz runtimes, verifies SHA-1 assets, and builds LaunchPlan.',
  },
  {
    step: '03',
    title: 'Rust Android EGL & ANativeWindow GLFW Shim (libglfw.so)',
    file: 'crates/kraftr-glfw/src/lib.rs',
    summary:
      'Implements the GLFW 3 C ABI in pure Rust backed by libEGL.so, libGLESv2.so, and libkraftr_jni.so surface/input symbols so LWJGL 3 renders Minecraft natively onto the Android SurfaceView.',
  },
  {
    step: '04',
    title: 'Isolated :game Process, Preloaded libjvm.so & JLI_Launch',
    file: 'crates/kraftr-jni/src/lib.rs',
    summary:
      'Binds ANativeWindow_fromSurface, configures renderer overrides (GL4ES, VirGL, Zink Vulkan, ANGLE), redirects stdout/stderr pipes, preloads libjvm.so with RTLD_GLOBAL, and invokes JLI_Launch.',
  },
];

const RENDERERS = [
  {
    name: 'GL4ES (OpenGL ES 3.0)',
    lib: 'libgl4es_114.so',
    env: 'POJAV_RENDERER=opengles2 · LIBGL_ES=3',
    role: 'Broad compatibility OpenGL 2.1/3.x translation across Adreno, Mali, and PowerVR GPUs.',
  },
  {
    name: 'Zink (Mesa Vulkan GL 4.6)',
    lib: 'libGL_zink.so',
    env: 'GALLIUM_DRIVER=zink · MESA_GL_VERSION_OVERRIDE=4.6',
    role: 'Vulkan-backed desktop OpenGL 4.6 for modern Snapdragon/Dimensity devices and Iris shaders.',
  },
  {
    name: 'VirGL (OpenGL 4.3)',
    lib: 'libvirgl_test_server.so',
    env: 'POJAV_RENDERER=virgl · GALLIUM_DRIVER=virpipe',
    role: 'Desktop OpenGL 4.3 translation via VirGL socket server for legacy shader compatibility.',
  },
  {
    name: 'ANGLE (Vulkan ES)',
    lib: 'libEGL_angle.so',
    env: 'POJAV_RENDERER=opengles3_angle · ANGLE_DEFAULT_PLATFORM=vulkan',
    role: 'Google ANGLE OpenGL ES over Vulkan for driver stability on newer Android builds.',
  },
];

export function ArchitectureView({ onOpenFile }: ArchitectureViewProps) {
  return (
    <div className="space-y-10">
      <section className="space-y-4">
        <div>
          <h2 className="text-xl font-semibold text-slate-100">
            PojavLauncher-Inspired Native Rust Architecture
          </h2>
          <p className="text-sm text-slate-400 mt-1 max-w-3xl">
            Every component of the APK runs natively on Android NDK and OpenJDK without WebView or
            Node.js. Select any stage below to inspect its implementation file directly.
          </p>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          {LAYERS.map((layer) => (
            <div
              key={layer.step}
              className="border border-slate-800 rounded-xl bg-slate-900/60 p-5 flex flex-col justify-between gap-4"
            >
              <div className="space-y-2">
                <p className="text-xs font-mono text-emerald-400">
                  Stage {layer.step}
                </p>
                <h3 className="text-base font-semibold text-slate-100">{layer.title}</h3>
                <p className="text-sm text-slate-400 leading-relaxed">{layer.summary}</p>
              </div>
              <div className="pt-3 border-t border-slate-800/80 flex items-center justify-between gap-3">
                <span className="font-mono text-xs text-slate-400 truncate">{layer.file}</span>
                <button
                  type="button"
                  onClick={() => onOpenFile(layer.file)}
                  className="text-xs font-medium text-emerald-400 hover:text-emerald-300 whitespace-nowrap shrink-0"
                >
                  Inspect Code
                </button>
              </div>
            </div>
          ))}
        </div>
      </section>

      <section className="space-y-4">
        <div>
          <h2 className="text-xl font-semibold text-slate-100">
            Android OpenGL / Vulkan Renderer Pipeline
          </h2>
          <p className="text-sm text-slate-400 mt-1">
            Defined in <span className="font-mono text-slate-300">crates/kraftr-core/src/renderer.rs</span> and exported to the `:game` JVM process before LWJGL initialization.
          </p>
        </div>

        <div className="border border-slate-800 rounded-xl overflow-hidden bg-slate-900/60">
          <table className="w-full text-left border-collapse text-sm">
            <thead>
              <tr className="border-b border-slate-800 text-xs text-slate-400">
                <th className="py-3 px-4 font-medium">Backend</th>
                <th className="py-3 px-4 font-medium">Shared Library</th>
                <th className="py-3 px-4 font-medium">Environment Overrides</th>
                <th className="py-3 px-4 font-medium">Target Use Case</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/70">
              {RENDERERS.map((r) => (
                <tr key={r.name} className="hover:bg-slate-800/30">
                  <td className="py-3 px-4 font-medium text-slate-100 whitespace-nowrap">
                    {r.name}
                  </td>
                  <td className="py-3 px-4 font-mono text-xs text-emerald-400 whitespace-nowrap">
                    {r.lib}
                  </td>
                  <td className="py-3 px-4 font-mono text-xs text-slate-300">{r.env}</td>
                  <td className="py-3 px-4 text-slate-400">{r.role}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
