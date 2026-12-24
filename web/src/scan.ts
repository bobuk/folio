// The code of an invitation from a photo of it. The photo is read here and kept nowhere.
import decodeQR from 'qr/decode.js';

/** The sides to try: a small code in a large photo, and a large one with noise. */
const SIDES = [1024, 1800, 600];

/** The text of the QR code in the picture, or null. */
export async function read(photo: Blob): Promise<string | null> {
  const picture = await createImageBitmap(photo).catch(() => null);
  if (!picture) return null;
  try {
    for (const side of SIDES) {
      const scale = Math.min(1, side / Math.max(picture.width, picture.height));
      const canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(picture.width * scale));
      canvas.height = Math.max(1, Math.round(picture.height * scale));
      const pen = canvas.getContext('2d', { willReadFrequently: true });
      if (!pen) return null;
      pen.drawImage(picture, 0, 0, canvas.width, canvas.height);
      try {
        return decodeQR(pen.getImageData(0, 0, canvas.width, canvas.height));
      } catch {
        // Not at this size.
      }
    }
    return null;
  } finally {
    picture.close();
  }
}
