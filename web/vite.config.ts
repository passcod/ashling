import { createHash } from "node:crypto";
import { defineConfig, type Plugin } from "vite";
import solid from "@solidjs/vite-plugin";

const WORKER = "sw.js";
/** What runs speech recognition: large, and not needed by most, so it's fetched when it is. */
const RECOGNITION = /\/ort-.*\.wasm$/;

/** Tells the service worker which files make up this build, and names the version after them. */
function listFiles(): Plugin {
  return {
    name: "ashling:list-files",
    apply: "build",
    generateBundle: {
      order: "post",
      handler(_options, bundle) {
        const worker = bundle[WORKER];
        if (worker?.type !== "chunk") this.error("the service worker is missing from the build");
        const files = Object.values(bundle)
          .filter((file) => file !== worker && !RECOGNITION.test(file.fileName))
          .toSorted((a, b) => (a.fileName < b.fileName ? -1 : 1));
        const hash = createHash("sha256").update(worker.code);
        for (const file of files) {
          hash.update(file.fileName).update(file.type === "chunk" ? file.code : file.source);
        }
        worker.code = worker.code
          .replaceAll("EDITOR_FILES", JSON.stringify(files.map((file) => `./${file.fileName}`)))
          .replaceAll("EDITOR_VERSION", JSON.stringify(hash.digest("hex").slice(0, 16)));
      },
    },
  };
}

export default defineConfig({
  // Relative, so the build works from any path.
  base: "./",
  plugins: [solid(), listFiles()],
  // For trying accounts: `just serve --in-memory --origin http://localhost:5173`.
  server: { proxy: { "/api": { target: "http://localhost:8080", ws: true } } },
  worker: { format: "es" },
  build: {
    target: "es2023",
    rolldownOptions: {
      input: { index: "index.html", sw: "src/worker/sw.ts" },
      output: {
        // The browser finds newer versions by checking this one address, so it can't have a hash.
        entryFileNames: (chunk) => (chunk.name === "sw" ? WORKER : "assets/[name]-[hash].js"),
      },
    },
  },
});
