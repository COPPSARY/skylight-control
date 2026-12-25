// Facts shown on the site. Every number here was measured on the release build.
export const release = {
  version: "0.2.0",
  file: "SkylightControlSetup.exe",
  size: "2.1 MB",
  sha256: "aa35781a6db164e3716ef8e48b5ca6b70421620b62192249f0660b5b1ea63c7c",
  date: "December 2026",
};
export const repo = "https://github.com/COPPSARY/skylight-control";
export const downloadUrl = `${repo}/releases/download/v${release.version}/${release.file}`;
export const memory = { tray: 9, open: 23, before: 110, disk: 4.8 };

export const supportedDevice = "ROG Zephyrus M16 (GU604VI)";
