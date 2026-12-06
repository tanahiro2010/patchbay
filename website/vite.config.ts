import { readFileSync } from "node:fs";
import { defineConfig } from "vite";
import { oxContent } from "@ox-content/vite-plugin";
import { createLayout } from "./theme/Layout.tsx";

const css = readFileSync(new URL("./theme/site.css", import.meta.url), "utf8");

export default defineConfig({
  plugins: [
    oxContent({
      srcDir: "content",
      outDir: "dist",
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
