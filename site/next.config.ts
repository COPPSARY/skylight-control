import type { NextConfig } from "next";

// Static export: every page is plain HTML in out/, so Vercel (or any static host) serves it as is.
const config: NextConfig = {
  output: "export",
  trailingSlash: false,
  images: { unoptimized: true },
  poweredByHeader: false,
};

export default config;
