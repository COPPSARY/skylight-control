# Armourless website

This is a standalone static Vite project. It does not import the desktop app or require Rust, Tauri, React, or access to laptop hardware. It can remain in this repository or be moved into its own repository together with the root LICENSE file.

## Local development

From this directory, run `npm ci` then `npm run dev`. Open http://localhost:1421. Build with `npm run build`; generated files go into `site/dist/`.

## Vercel

1. Import the Armourless GitHub repository.
2. Set **Root Directory** to `site`.
3. Set **Framework Preset** to Vite (also declared in `vercel.json`).
4. Use **Build Command** `npm run build` and **Output Directory** `dist`.
5. Deploy. No environment variables or backend are required.

Vercel installs only this website's dependencies. It does not compile or deploy the desktop application. If moved into a separate repository, use the repository root instead of `site` as the Root Directory.
