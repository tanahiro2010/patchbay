import { readFileSync } from "node:fs";
import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";
import { oxContent } from "@ox-content/vite-plugin";
import { createLayout } from "./theme/Layout.tsx";

const css = readFileSync(new URL("./theme/site.css", import.meta.url), "utf8");

export default defineConfig({
  plugins: [
    cloudflare(),
    oxContent({
      srcDir: "content",
      outDir: ".cloudflare/output/v1/workers/default/assets",
      search: false,
      docs: false,
      ssg: {
        siteName: "Device Switcher",
        render: createLayout(css),
        externalizeAssets: false,
        minifyHtml: true,
      },
    }),
  ],
});
