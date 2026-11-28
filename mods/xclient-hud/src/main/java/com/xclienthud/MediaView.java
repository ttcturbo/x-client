package com.xclienthud;

import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.InputConstants;
import com.mojang.blaze3d.platform.Window;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.renderer.RenderPipelines;

/**
 * Media Player HUD: where the player sits and how it moves. X Client plays the link off-screen (the same player as
 * the launcher's Video HUD) and owns the layout, in its CSS pixels relative to the game window; we turn that into
 * framebuffer pixels, ease towards it every frame, and report the mouse back in framebuffer pixels.
 *
 * Ported from the 1.21.11 X Client Video mod. Minecraft 26.3 has no GLFW, so the display scale comes from X Client
 * instead of the window, and mouse buttons go through InputConstants (26.3 numbers them from 1).
 */
public final class MediaView {
   public static final String FEATURE = "media_player";
   /** Higher = snappier. ~30 settles a drag in a few frames without any visible lag. */
   private static final float FOLLOW = 30f;
   private static final long FADE_NANOS = 180_000_000L;
   /** Show / Hide: how long the slide off the screen (and back) takes. */
   private static final float HIDE_SECONDS = 0.22f;

   // Target layout from X Client (CSS px), and its CSS px -> framebuffer px scale.
   private static volatile boolean visible;
   private static volatile float bx, by, bw, bh;
   private static volatile float layoutScale = 1f;
   private static volatile float slideDx, slideDy;
   private static volatile long slideStart, slideNanos;
   private static volatile long shownAt;
   private static volatile boolean typing;
   /** Hidden with Show / Hide (the video keeps playing). */
   private static volatile boolean userHidden;
   /** Last message from X Client about playback (shown in the Media Player menu). */
   private static volatile String status = "";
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
   private static boolean stoppedForToggle;

   private MediaView() {
   }

   // ---------------------------------------------------------------- bridge events

   static void onConnected() {
      sentW = sentH = 0;
   }

   static void onDisconnected() {
      visible = false;
      typing = false;
      MediaFrames.clear();
      Minecraft mc = Minecraft.getInstance();
      mc.execute(() -> {
         capturing = hovering = false;
         if (mc.gui.screen() instanceof MediaTypingScreen t) {
            mc.gui.setScreen(t.previous);
         }
      });
   }

   static void onMessage(JsonObject m) {
      String t = m.get("t").getAsString();
      if (m.has("s")) {
         float s = m.get("s").getAsFloat();
         if (s > 0) {
            layoutScale = s;
         }
      }
      switch (t) {
         case "show", "bounds" -> {
            bx = m.get("x").getAsFloat();
            by = m.get("y").getAsFloat();
            bw = m.get("w").getAsFloat();
            bh = m.get("h").getAsFloat();
            if (t.equals("show") && !visible) {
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
            MediaFrames.clear();
         }
         case "status" -> status = m.has("message") ? m.get("message").getAsString() : "";
         case "typing" -> {
            boolean on = m.get("on").getAsBoolean();
            typing = on;
            Minecraft mc = Minecraft.getInstance();
            mc.execute(() -> {
               Screen screen = mc.gui.screen();
               if (on && !(screen instanceof MediaTypingScreen)) {
                  mc.gui.setScreen(new MediaTypingScreen(screen));
               } else if (!on && screen instanceof MediaTypingScreen ts) {
                  mc.gui.setScreen(ts.previous);
               }
            });
         }
         default -> {
         }
      }
   }

   // ---------------------------------------------------------------- controls (Media Player menu)

   public static boolean connected() {
      return MediaBridge.isConnected();
   }

   public static boolean hasVideo() {
      return visible && slideNanos == 0;
   }

   public static String status() {
      return status;
   }

   /** Ask X Client to play a link; it answers with a "status" message. */
   public static void play(String url) {
      status = "Starting…";
      JsonObject o = new JsonObject();
      o.addProperty("t", "play");
      o.addProperty("url", url);
      MediaBridge.send(o);
   }

   public static void stop() {
      MediaBridge.send("stop");
   }

   public static boolean isUserHidden() {
      return userHidden;
   }

   public static void setUserHidden(boolean hide) {
      userHidden = hide;
      if (hide) {
         Minecraft mc = Minecraft.getInstance();
         mc.execute(() -> {
            if (capturing) {
               sendMouse("up", lastMx, lastMy);
            }
            capturing = false;
            if (hovering) {
               leave();
            }
         });
      }
   }

   private static boolean enabled() {
      return ModMenuPrefs.on(FEATURE);
   }

   // ---------------------------------------------------------------- per tick

   public static void tick(Minecraft mc) {
      Window w = mc.getWindow();
      if (MediaBridge.isConnected() && (w.getWidth() != sentW || w.getHeight() != sentH)) {
         sentW = w.getWidth();
         sentH = w.getHeight();
         JsonObject o = new JsonObject();
         o.addProperty("t", "size");
         o.addProperty("w", sentW);
         o.addProperty("h", sentH);
         // 0: X Client fills in the display scale (26.3 has no GLFW to ask) and sends it back with the layout.
         o.addProperty("scale", 0);
         MediaBridge.send(o);
      }
      // Turned off in the menu while playing: stop the player once.
      if (!enabled()) {
         if (visible && !stoppedForToggle) {
            stop();
            stoppedForToggle = true;
         }
      } else {
         stoppedForToggle = false;
      }
      // Back in the game with the cursor grabbed: the player can't be hovered any more.
      if (mc.gui.screen() == null && (hovering || capturing)) {
         if (capturing) {
            sendMouse("up", lastMx, lastMy);
         }
         capturing = false;
         leave();
      }
   }

   // ---------------------------------------------------------------- drawing

   public static void draw(GuiGraphicsExtractor g) {
      if (!visible || !enabled() || !MediaFrames.prepare()) {
         lastDraw = 0;
         return;
      }
      Minecraft mc = Minecraft.getInstance();
      float s = layoutScale;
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
      if (hideAmt >= 1f) {
         return;
      }
      if (hideAmt > 0f) {
         // Slide out past the nearest edge of the window, and back the same way.
         Window win = mc.getWindow();
         float h = hideAmt * hideAmt * (3 - 2 * hideAmt);
         float left = cx + cw, right = win.getWidth() - cx, up = cy + ch, down = win.getHeight() - cy;
         float min = Math.min(Math.min(left, right), Math.min(up, down));
         if (min == left) {
            ox = -left * h;
         } else if (min == right) {
            ox = right * h;
         } else if (min == up) {
            oy = -up * h;
         } else {
            oy = down * h;
         }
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

      int texW = MediaFrames.texWidth();
      int texH = MediaFrames.texHeight();
      float gui = mc.getWindow().getGuiScale();
      g.pose().pushMatrix();
      g.pose().translate((cx + ox) / gui, (cy + oy) / gui);
      g.pose().scale(cw / gui / texW, ch / gui / texH);
      g.blit(RenderPipelines.GUI_TEXTURED, MediaFrames.TEXTURE, 0, 0, 0f, 0f, texW, texH, texW, texH, color);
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
      if (!visible || slideNanos > 0 || userHidden || !enabled()) {
         return false;
      }
      float s = layoutScale;
      return x >= bx * s && y >= by * s && x < (bx + bw) * s && y < (by + bh) * s;
   }

   /** Every frame while a screen is open: hover in/out and movement. */
   public static void trackMouse() {
      double x = mouseX();
      double y = mouseY();
      boolean in = inside(x, y);
      if (in || capturing) {
         hovering = true;
         if (x != lastMx || y != lastMy) {
            sendMouse("move", x, y);
         }
      } else if (hovering) {
         leave();
      }
      lastMx = x;
      lastMy = y;
   }

   /** @return true when the click landed on the player (so the screen must not see it). */
   public static boolean mouseDown(int button) {
      double x = mouseX();
      double y = mouseY();
      if (!inside(x, y)) {
         // Clicking away while typing a link gives the keyboard back to the game.
         if (typing) {
            MediaBridge.send("blur");
         }
         return false;
      }
      capturing = true;
      hovering = true;
      sendButton("down", x, y, button);
      return true;
   }

   public static boolean mouseUp(int button) {
      if (!capturing) {
         return false;
      }
      double x = mouseX();
      double y = mouseY();
      capturing = false;
      sendButton("up", x, y, button);
      if (!inside(x, y)) {
         leave();
      }
      return true;
   }

   public static boolean scroll(double amount) {
      double x = mouseX();
      double y = mouseY();
      if (!inside(x, y) || amount == 0) {
         return false;
      }
      JsonObject o = new JsonObject();
      o.addProperty("t", "wheel");
      o.addProperty("x", x);
      o.addProperty("y", y);
      o.addProperty("dy", amount);
      MediaBridge.send(o);
      return true;
   }

   public static void screenClosed() {
      // Swapping between chat and the typing screen isn't leaving the player.
      Minecraft mc = Minecraft.getInstance();
      mc.execute(() -> {
         if (mc.gui.screen() == null && (hovering || capturing)) {
            capturing = false;
            leave();
         }
      });
   }

   private static void leave() {
      hovering = false;
      lastMx = lastMy = Double.NaN;
      MediaBridge.send("leave");
   }

   private static void sendMouse(String kind, double x, double y) {
      sendButton(kind, x, y, InputConstants.MOUSE_BUTTON_LEFT);
   }

   private static void sendButton(String kind, double x, double y, int button) {
      if (Double.isNaN(x)) {
         return;
      }
      JsonObject o = new JsonObject();
      o.addProperty("t", "mouse");
      o.addProperty("kind", kind);
      o.addProperty("x", x);
      o.addProperty("y", y);
      o.addProperty(
         "button",
         button == InputConstants.MOUSE_BUTTON_RIGHT ? "right" : button == InputConstants.MOUSE_BUTTON_MIDDLE ? "middle" : "left"
      );
      MediaBridge.send(o);
   }
}
