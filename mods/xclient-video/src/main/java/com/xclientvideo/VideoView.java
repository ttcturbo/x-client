package com.xclientvideo;

import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.Window;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.renderer.RenderPipelines;
import org.lwjgl.glfw.GLFW;

/**
 * Where the player sits and how it moves. X Client owns the layout (in its CSS pixels,
 * relative to the game window); we turn that into framebuffer pixels, ease towards it
 * every frame, and report the mouse back in framebuffer pixels.
 */
public final class VideoView {
    /** Higher = snappier. ~30 settles a drag in a few frames without any visible lag. */
    private static final float FOLLOW = 30f;
    private static final long FADE_NANOS = 180_000_000L;
    /** Show / Hide key: how long the slide off the screen (and back) takes. */
    private static final float HIDE_SECONDS = 0.22f;

    // Target layout from X Client (CSS px).
    private static volatile boolean visible;
    private static volatile float bx, by, bw, bh;
    private static volatile float slideDx, slideDy;
    private static volatile long slideStart, slideNanos;
    private static volatile long shownAt;
    private static volatile boolean typing;
    /** Hidden with the Show / Hide key (the video keeps playing). */
    private static volatile boolean userHidden;
    /** 0 = on screen, 1 = fully slid away (render thread). */
    private static float hideAmt;

    // What is drawn right now (framebuffer px), eased towards the target.
    private static float cx, cy, cw, ch;
    private static boolean placed;
    private static long lastDraw;

    // Mouse forwarding state (render thread).
    private static boolean hovering;
    private static boolean capturing;
    private static double lastMx = Double.NaN, lastMy = Double.NaN;

    // Last size reported to X Client.
    private static int sentW, sentH;
    private static float sentScale;

    private VideoView() {}

    // ---------------------------------------------------------------- bridge events

    static void onConnected() {
        sentW = sentH = 0;
        sentScale = 0;
    }

    static void onDisconnected() {
        visible = false;
        typing = false;
        VideoFrames.clear();
        Minecraft mc = Minecraft.getInstance();
        mc.execute(() -> {
            capturing = hovering = false;
            if (mc.screen instanceof VideoTypingScreen t) mc.setScreen(t.previous);
        });
    }

    static void onMessage(JsonObject m) {
        switch (m.get("t").getAsString()) {
            case "show", "bounds" -> {
                bx = m.get("x").getAsFloat();
                by = m.get("y").getAsFloat();
                bw = m.get("w").getAsFloat();
                bh = m.get("h").getAsFloat();
                if (m.get("t").getAsString().equals("show") && !visible) {
                    slideNanos = 0;
                    userHidden = false;
                    hideAmt = 0;
                    placed = false;
                    shownAt = System.nanoTime();
                    visible = true;
                }
            }
            case "slide" -> {
                slideDx = m.get("dx").getAsFloat();
                slideDy = m.get("dy").getAsFloat();
                slideNanos = m.get("ms").getAsLong() * 1_000_000L;
                slideStart = System.nanoTime();
            }
            case "hide" -> {
                visible = false;
                slideNanos = 0;
                VideoFrames.clear();
            }
            case "typing" -> {
                boolean on = m.get("on").getAsBoolean();
                typing = on;
                Minecraft mc = Minecraft.getInstance();
                mc.execute(() -> {
                    if (on && !(mc.screen instanceof VideoTypingScreen)) mc.setScreen(new VideoTypingScreen(mc.screen));
                    else if (!on && mc.screen instanceof VideoTypingScreen t) mc.setScreen(t.previous);
                });
            }
            default -> {}
        }
    }

    // ---------------------------------------------------------------- show / hide key

    static boolean hasVideo() {
        return visible && slideNanos == 0;
    }

    static boolean isUserHidden() {
        return userHidden;
    }

    static void setUserHidden(boolean hide) {
        userHidden = hide;
        if (hide) {
            Minecraft mc = Minecraft.getInstance();
            mc.execute(() -> {
                if (capturing) sendMouse("up", lastMx, lastMy);
                capturing = false;
                if (hovering) leave();
            });
        }
    }

    // ---------------------------------------------------------------- per tick

    static void tick(Minecraft mc) {
        Window w = mc.getWindow();
        float[] sx = new float[1];
        float[] sy = new float[1];
        GLFW.glfwGetWindowContentScale(w.handle(), sx, sy);
        float scale = sx[0] > 0 ? sx[0] : 1f;
        if (VideoBridge.isConnected() && (w.getWidth() != sentW || w.getHeight() != sentH || scale != sentScale)) {
            sentW = w.getWidth();
            sentH = w.getHeight();
            sentScale = scale;
            JsonObject o = new JsonObject();
            o.addProperty("t", "size");
            o.addProperty("w", sentW);
            o.addProperty("h", sentH);
            o.addProperty("scale", scale);
            VideoBridge.send(o);
        }
        // Back in the game with the cursor grabbed: the player can't be hovered any more.
        if (mc.screen == null && (hovering || capturing)) {
            if (capturing) sendMouse("up", lastMx, lastMy);
            capturing = false;
            leave();
        }
    }

    // ---------------------------------------------------------------- drawing

    private static float scale() {
        return sentScale > 0 ? sentScale : 1f;
    }

    static void draw(GuiGraphics g) {
        if (!visible || !VideoFrames.prepare()) {
            lastDraw = 0;
            return;
        }
        Minecraft mc = Minecraft.getInstance();
        float s = scale();
        float tx = bx * s, ty = by * s, tw = bw * s, th = bh * s;

        long now = System.nanoTime();
        float dt = lastDraw == 0 ? 1f : Math.min(0.1f, (now - lastDraw) / 1e9f);
        lastDraw = now;
        if (!placed) {
            cx = tx;
            cy = ty;
            cw = tw;
            ch = th;
            placed = true;
        } else {
            float k = 1f - (float) Math.exp(-FOLLOW * dt);
            cx += (tx - cx) * k;
            cy += (ty - cy) * k;
            cw += (tw - cw) * k;
            ch += (th - ch) * k;
            // Close enough: lock on so it never shimmers by a sub-pixel.
            if (Math.abs(tx - cx) < 0.25f && Math.abs(ty - cy) < 0.25f && Math.abs(tw - cw) < 0.25f) {
                cx = tx;
                cy = ty;
                cw = tw;
                ch = th;
            }
        }

        float ox = 0, oy = 0;
        float step = dt / HIDE_SECONDS;
        hideAmt = userHidden ? Math.min(1f, hideAmt + step) : Math.max(0f, hideAmt - step);
        if (hideAmt >= 1f) return;
        if (hideAmt > 0f) {
            // Slide out past the nearest edge of the window, and back the same way.
            Window win = mc.getWindow();
            float h = hideAmt * hideAmt * (3 - 2 * hideAmt);
            float left = cx + cw, right = win.getWidth() - cx, up = cy + ch, down = win.getHeight() - cy;
            float min = Math.min(Math.min(left, right), Math.min(up, down));
            if (min == left) ox = -left * h;
            else if (min == right) ox = right * h;
            else if (min == up) oy = -up * h;
            else oy = down * h;
        }
        if (slideNanos > 0) {
            float p = Math.min(1f, (now - slideStart) / (float) slideNanos);
            float e = p * p; // ease in: starts gently, leaves quickly
            ox += slideDx * s * e;
            oy += slideDy * s * e;
        }

        float alpha = Math.min(1f, (now - shownAt) / (float) FADE_NANOS);
        alpha = alpha * alpha * (3 - 2 * alpha);
        alpha *= 1f - hideAmt;
        int color = ((int) (alpha * 255) << 24) | 0xFFFFFF;

        int texW = VideoFrames.texWidth();
        int texH = VideoFrames.texHeight();
        float gui = mc.getWindow().getGuiScale();
        g.pose().pushMatrix();
        g.pose().translate((cx + ox) / gui, (cy + oy) / gui);
        g.pose().scale(cw / gui / texW, ch / gui / texH);
        g.blit(RenderPipelines.GUI_TEXTURED, VideoFrames.TEXTURE, 0, 0, 0f, 0f, texW, texH, texW, texH, color);
        g.pose().popMatrix();
    }

    // ---------------------------------------------------------------- mouse

    private static double mouseX() {
        Window w = Minecraft.getInstance().getWindow();
        return Minecraft.getInstance().mouseHandler.xpos() * w.getWidth() / Math.max(1, w.getScreenWidth());
    }

    private static double mouseY() {
        Window w = Minecraft.getInstance().getWindow();
        return Minecraft.getInstance().mouseHandler.ypos() * w.getHeight() / Math.max(1, w.getScreenHeight());
    }

    private static boolean inside(double x, double y) {
        if (!visible || slideNanos > 0 || userHidden) return false;
        float s = scale();
        return x >= bx * s && y >= by * s && x < (bx + bw) * s && y < (by + bh) * s;
    }

    /** Every frame while a screen is open: hover in/out and movement. */
    static void trackMouse() {
        double x = mouseX();
        double y = mouseY();
        boolean in = inside(x, y);
        if (in || capturing) {
            hovering = true;
            if (x != lastMx || y != lastMy) sendMouse("move", x, y);
        } else if (hovering) {
            leave();
        }
        lastMx = x;
        lastMy = y;
    }

    static boolean isCapturing() {
        return capturing;
    }

    /** @return true when the click landed on the player (so the screen must not see it). */
    static boolean mouseDown(int button) {
        double x = mouseX();
        double y = mouseY();
        if (!inside(x, y)) {
            // Clicking away while typing a link gives the keyboard back to the game.
            if (typing) VideoBridge.send("blur");
            return false;
        }
        capturing = true;
        hovering = true;
        sendButton("down", x, y, button);
        return true;
    }

    static boolean mouseUp(int button) {
        if (!capturing) return false;
        double x = mouseX();
        double y = mouseY();
        capturing = false;
        sendButton("up", x, y, button);
        if (!inside(x, y)) leave();
        return true;
    }

    static boolean scroll(double amount) {
        double x = mouseX();
        double y = mouseY();
        if (!inside(x, y) || amount == 0) return false;
        JsonObject o = new JsonObject();
        o.addProperty("t", "wheel");
        o.addProperty("x", x);
        o.addProperty("y", y);
        o.addProperty("dy", amount);
        VideoBridge.send(o);
        return true;
    }

    static void screenClosed() {
        // Swapping between chat and the typing screen isn't leaving the player.
        Minecraft mc = Minecraft.getInstance();
        mc.execute(() -> {
            if (mc.screen == null && (hovering || capturing)) {
                capturing = false;
                leave();
            }
        });
    }

    private static void leave() {
        hovering = false;
        lastMx = lastMy = Double.NaN;
        VideoBridge.send("leave");
    }

    private static void sendMouse(String kind, double x, double y) {
        sendButton(kind, x, y, 0);
    }

    private static void sendButton(String kind, double x, double y, int button) {
        if (Double.isNaN(x)) return;
        JsonObject o = new JsonObject();
        o.addProperty("t", "mouse");
        o.addProperty("kind", kind);
        o.addProperty("x", x);
        o.addProperty("y", y);
        o.addProperty("button", button == 1 ? "right" : button == 2 ? "middle" : "left");
        VideoBridge.send(o);
    }
}
