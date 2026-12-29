// Keep both the original file and the resized pixels on this device.
export async function readPhoto(file, label) {
    if (file.size > 20 * 1024 * 1024) throw new Error("size");
    const bitmap = await createImageBitmap(file);
    try {
        const scale = Math.min(1, 1440 / Math.max(bitmap.width, bitmap.height));
        const canvas = document.createElement("canvas");
        canvas.width = Math.round(bitmap.width * scale);
        canvas.height = Math.round(bitmap.height * scale);
        const ctx = canvas.getContext("2d", { alpha: false });
        ctx.fillStyle = "white";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
        if (label) {
            if (!("TextDetector" in window)) return "";
            const lines = await new TextDetector().detect(canvas);
            return lines.map(line => line.rawValue).join(" ").slice(0, 200);
        }
        const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
        // Prefix the luminance plane with its width in big-endian order.
        const bytes = new Uint8Array(2 + data.length / 4);
        new DataView(bytes.buffer).setUint16(0, canvas.width);
        for (let i = 0; i < data.length; i += 4) {
            bytes[2 + i / 4] = (data[i] + 2 * data[i+1] + data[i+2]) >> 2;
        }
        return bytes;
    } finally {
        bitmap.close();
    }
}
