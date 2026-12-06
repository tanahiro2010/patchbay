import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "device-switcher",
    compatibilityDate: "2026-11-21",
    workersDev: true,
    previewUrls: true,
    assets: {
      htmlHandling: "auto-trailing-slash",
      notFoundHandling: "404-page",
    },
  },
});
