# Armourless website

A static Next.js site (`output: "export"`). It does not import the desktop app or need Rust, Tauri or laptop hardware.

## Local development

From this directory: `npm ci`, then `npm run dev` and open http://127.0.0.1:1421. `npm run build` writes plain HTML to `site/out/`.

## Vercel

1. Import the Armourless GitHub repository.
2. Set **Root Directory** to `site`.
3. Leave the framework preset on **Next.js** (also declared in `vercel.json`) and the build settings on their defaults.
4. Deploy. No environment variables or backend are required.

Vercel installs only this website's dependencies; it does not build the desktop app.
