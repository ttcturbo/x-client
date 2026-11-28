package com.xclienthud;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.IntBuffer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.resources.Identifier;
import org.lwjgl.system.MemoryUtil;

/**
 * Latest player frame (Minecraft 26.3: FilterMode moved to com.mojang.renderpearl). The bridge thread patches dirty rectangles into an RGBA buffer;
 * the render thread copies it into a texture once per new frame (never more often).
 */
public final class MediaFrames {
    public static final Identifier TEXTURE = Identifier.fromNamespaceAndPath(XClientHudClient.MOD_ID, "media_player");

    private static final Object lock = new Object();
    private static ByteBuffer pixels;
    private static IntBuffer pixelInts;
    private static int width;
    private static int height;
    private static boolean dirty;
    private static int[] row = new int[0];

    private static MediaTexture texture;
    private static int texWidth;
    private static int texHeight;

    private MediaFrames() {}

    /** Bridge thread: copy a BGRA (premultiplied) rectangle in as straight RGBA. */
    static void apply(int fullW, int fullH, int x, int y, int w, int h, byte[] bgra) {
        if (fullW <= 0 || fullH <= 0 || x + w > fullW || y + h > fullH) return;
        synchronized (lock) {
            if (fullW != width || fullH != height) {
                // Only a full frame can start a new size.
                if (x != 0 || y != 0 || w != fullW || h != fullH) return;
                pixels = ByteBuffer.allocateDirect(fullW * fullH * 4).order(ByteOrder.LITTLE_ENDIAN);
                pixelInts = pixels.asIntBuffer();
                width = fullW;
                height = fullH;
            }
            if (row.length < w) row = new int[w];
            int src = 0;
            for (int yy = 0; yy < h; yy++) {
                for (int xx = 0; xx < w; xx++, src += 4) {
                    int b = bgra[src] & 0xFF;
                    int g = bgra[src + 1] & 0xFF;
                    int r = bgra[src + 2] & 0xFF;
                    int a = bgra[src + 3] & 0xFF;
                    if (a != 255 && a != 0) {
                        // Chromium hands us premultiplied alpha; Minecraft's GUI blends straight alpha.
                        r = Math.min(255, r * 255 / a);
                        g = Math.min(255, g * 255 / a);
                        b = Math.min(255, b * 255 / a);
                    }
                    row[xx] = a << 24 | b << 16 | g << 8 | r;
                }
                pixelInts.put((y + yy) * fullW + x, row, 0, w);
            }
            dirty = true;
        }
    }

    static void clear() {
        synchronized (lock) {
            pixels = null;
            pixelInts = null;
            width = height = 0;
            dirty = false;
        }
    }

    /** Render thread: upload the newest frame if there is one. Returns false until a frame exists. */
    static boolean prepare() {
        synchronized (lock) {
            if (pixels == null) return texture != null;
            if (dirty) {
                if (texture == null || texWidth != width || texHeight != height) {
                    texture = new MediaTexture(width, height);
                    texWidth = width;
                    texHeight = height;
                    // Replaces (and closes) the previous texture under the same id.
                    Minecraft.getInstance().getTextureManager().register(TEXTURE, texture);
                }
                MemoryUtil.memCopy(MemoryUtil.memAddress(pixels), texture.getPixels().getPointer(), (long) width * height * 4);
                dirty = false;
                texture.upload();
            }
        }
        return texture != null;
    }

    static int texWidth() {
        return texWidth;
    }

    static int texHeight() {
        return texHeight;
    }

    /** Smooth (linear) scaling, so the player stays clean at any size. */
    private static final class MediaTexture extends DynamicTexture {
        MediaTexture(int w, int h) {
            super(() -> "X Client media player", new NativeImage(NativeImage.Format.RGBA, w, h, false));
            this.sampler = RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR);
        }
    }
}
