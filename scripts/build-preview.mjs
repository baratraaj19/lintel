// Builds preview.html: the real notch frontend (src/notch.ts) and the real
// stylesheets, bundled into one file you can open in a browser tab.
//
//   bun run preview:notch
//
// Tauri's IPC is replaced by preview/host.ts, so this renders mock data with the
// app's own renderer, layout and transitions.

import { readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";

const root = join(import.meta.dir, "..");

const result = await Bun.build({
  entrypoints: [join(root, "preview/main.ts")],
  target: "browser",
  format: "esm",
});

if (!result.success) {
  for (const log of result.logs) console.error(log);
  process.exit(1);
}

const script = await result.outputs[0].text();

const styles = await Promise.all(
  ["src/theme.css", "src/notch.css", "preview/preview.css"].map((file) =>
    readFile(join(root, file), "utf8"),
  ),
);

// Reuse the app's own markup so the preview cannot drift from index.html.
const index = await readFile(join(root, "index.html"), "utf8");
const start = index.indexOf("<main");
const end = index.indexOf("</main>") + "</main>".length;
if (start < 0 || end < "</main>".length) {
  console.error("index.html has no <main> block to reuse");
  process.exit(1);
}
const markup = index.slice(start, end);

const html = `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="color-scheme" content="dark" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <title>Lintel — notch preview</title>
    <style>
${styles.join("\n")}
    </style>
  </head>
  <body>
${markup}
    <script type="module">
${script}
    </script>
  </body>
</html>
`;

await writeFile(join(root, "preview.html"), html);
console.log(`preview.html written (${(html.length / 1024).toFixed(1)} kB)`);
