// Original static displacement map; no animation loop or runtime dependency.
const canvas = document.createElement("canvas");
canvas.width = 256;
canvas.height = 64;
const context = canvas.getContext("2d");
if (context) {
  const image = context.createImageData(256, 64);
  const distance = (x, y) => {
    const a = Math.abs(x - 128) - 104,
      b = Math.abs(y - 32) - 8;
    return (
      Math.hypot(Math.max(a, 0), Math.max(b, 0)) +
      Math.min(Math.max(a, b), 0) -
      24
    );
  };
  for (let y = 0; y < 64; y++)
    for (let x = 0; x < 256; x++) {
      const d = distance(x, y),
        t = Math.max(0, Math.min(1, -d / 10)),
        s = d <= 0 ? Math.sin(t * Math.PI) : 0,
        i = (y * 256 + x) * 4;
      image.data[i] =
        128 + (distance(x + 0.5, y) - distance(x - 0.5, y)) * s * 110;
      image.data[i + 1] =
        128 + (distance(x, y + 0.5) - distance(x, y - 0.5)) * s * 110;
      image.data[i + 2] = 128;
      image.data[i + 3] = 255;
    }
  context.putImageData(image, 0, 0);
  const holder = document.createElement("div");
  holder.setAttribute("aria-hidden", "true");
  holder.className = "glass-definitions";
  holder.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg"><defs><filter id="site-liquid" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB"><feImage href="${canvas.toDataURL()}" width="100%" height="100%" preserveAspectRatio="none" result="rim"/><feDisplacementMap in="SourceGraphic" in2="rim" scale="26" xChannelSelector="R" yChannelSelector="G"/></filter></defs></svg>`;
  document.body.prepend(holder);
}
