import type { NextConfig } from "next";

// Static export: every page is plain HTML in out/, so Vercel (or any static host) serves it as is.
const config: NextConfig = {
  output: "export",
  trailingSlash: false,
  images: { unoptimized: true },
  poweredByHeader: false,
  devIndicators: false,
  // The repo root has its own lockfile (the desktop app); build only this folder.
  turbopack: { root: __dirname },
};

export default config;
