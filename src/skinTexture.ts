/**
 * Minecraft ignores the hat layer of an old 64×32 skin when that area is fully opaque
 * (often solid black). Do the same; if the image can't be read, skip it for 64×32 skins.
 */
export function drawHat(img: HTMLImageElement): boolean {
  if (img.naturalHeight * 2 !== img.naturalWidth) return true;
  try {
    const c = document.createElement('canvas');
    c.width = img.naturalWidth;
    c.height = img.naturalHeight;
    const ctx = c.getContext('2d');
    if (!ctx) return false;
    ctx.drawImage(img, 0, 0);
    const scale = img.naturalWidth / 64;
    const data = ctx.getImageData(32 * scale, 0, 32 * scale, 16 * scale).data;
    for (let i = 3; i < data.length; i += 4) {
      if (data[i] < 128) return true;
    }
    return false;
  } catch {
    return false;
  }
}
