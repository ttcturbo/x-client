package com.xclienthud;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.level.ClipContext;
import net.minecraft.world.phys.HitResult;
import net.minecraft.world.phys.Vec3;
import org.joml.Matrix3x2fStack;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/**
 * Draws waypoints on the HUD: a light beam rising from the spot, a nameplate with icon,
 * distance and coords, arrows on the screen edge for waypoints you aren't facing, and a small
 * guide panel that tells you where the tracked waypoint is from where you're standing.
 *
 * Everything is projected from world space onto the HUD, so it always shows through walls
 * (optionally dimmed when something is in the way).
 */
public final class WaypointRenderer {
   private static final float[] SCRATCH = new float[2];
   private static final Quaternionf INV_ROT = new Quaternionf();
   private static final Vector3f REL = new Vector3f();
   private static final Vector3f REL_B = new Vector3f();
   private static final Vector3f REL_T = new Vector3f();
   private static final int PLATE_BG = 0x101014;
   private static final Map<String, Boolean> OCCLUDED = new HashMap<>();
   private static final Map<String, Long> OCCLUDED_AT = new HashMap<>();

   private WaypointRenderer() {
   }

   private record Entry(Waypoint w, double dist, float alpha) {
   }

   // ------------------------------------------------------------------ main

   /**
    * Your own waypoints follow the Waypoints switch, death markers follow Death Waypoint. Deaths are always
    * saved, so a death you choose to Track is drawn even with Death Waypoint off.
    */
   static boolean shows(Waypoint w, boolean showRegular, boolean showDeath) {
      return w.death ? showDeath || w.id.equals(WaypointStore.trackedId) : showRegular;
   }

   private static boolean anyShown(boolean showRegular, boolean showDeath) {
      if (showRegular || showDeath) {
         return true;
      }

      Waypoint tracked = WaypointStore.byId(WaypointStore.trackedId);
      return tracked != null && tracked.death;
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, Minecraft mc) {
      boolean showRegular = ModMenuPrefs.on("waypoints");
      boolean showDeath = ModMenuPrefs.on("death_waypoints");
      if (!anyShown(showRegular, showDeath) || mc.player == null || mc.level == null) {
         drawToast(graphics, font);
         return;
      }

      WaypointStore.tick();
      List<Waypoint> list = WaypointStore.all();
      Camera camera = mc.gameRenderer.mainCamera();
      if (list.isEmpty() || !camera.isInitialized()) {
         drawToast(graphics, font);
         return;
      }

      String dim = WaypointStore.dimensionId(mc);
      Vec3 eye = camera.position();
      int guiW = graphics.guiWidth();
      int guiH = graphics.guiHeight();
      graphics.nextStratum();
      INV_ROT.set(camera.rotation()).conjugate();

      List<Entry> entries = new ArrayList<>();
      for (Waypoint w : list) {
         if (!w.hidden && dim.equals(w.dimension) && shows(w, showRegular, showDeath)) {
            double dist = w.distanceTo(eye.x, eye.y, eye.z);
            float a = visibility(mc, w, eye, dist);
            if (a > 0.03F) {
               entries.add(new Entry(w, dist, a));
            }
         }
      }

      // Far first so the closest nameplate ends up on top.
      entries.sort((p, q) -> Double.compare(q.dist, p.dist));
      if (WaypointStore.beam) {
         for (Entry e : entries) {
            drawBeam(graphics, mc, eye, e, guiW, guiH);
         }
      }

      int cx = guiW / 2;
      int cy = guiH / 2;
      for (Entry e : entries) {
         Waypoint w = e.w;
         double ay = w.y + 1.0;
         boolean front = projectWorldToGui(mc, camera, eye, w.cx(), ay, w.cz(), guiW, guiH, SCRATCH);
         int sx = Math.round(SCRATCH[0]);
         int sy = Math.round(SCRATCH[1]);
         boolean onScreen = front && sx >= 6 && sx <= guiW - 6 && sy >= 6 && sy <= guiH - 6;
         if (onScreen) {
            float look = (float)Math.hypot(sx - cx, sy - cy);
            drawMarker(graphics, font, mc, w, sx, sy, e.dist, e.alpha, look);
         } else if (WaypointStore.arrows) {
            float dx;
            float dy;
            if (front) {
               dx = SCRATCH[0] - cx;
               dy = SCRATCH[1] - cy;
            } else {
               REL.set((float)(w.cx() - eye.x), (float)(ay - eye.y), (float)(w.cz() - eye.z)).rotate(INV_ROT);
               dx = REL.x;
               dy = -REL.y;
            }

            drawEdgeArrow(graphics, font, w, dx, dy, e.dist, e.alpha, guiW, guiH);
         }
      }

      if (WaypointStore.guide) {
         drawGuide(graphics, font, mc, dim, showRegular, showDeath, guiW, guiH);
      }

      drawToast(graphics, font);
   }

   /** 0..1 opacity from distance limits, near fade and walls. */
   private static float visibility(Minecraft mc, Waypoint w, Vec3 eye, double dist) {
      float a = 1.0F;
      int max = WaypointStore.maxDistance;
      if (max > 0) {
         if (dist > max) {
            return 0.0F;
         }

         a *= clamp((float)((max - dist) / Math.max(8.0, max * 0.1)), 0.0F, 1.0F);
      }

      if (WaypointStore.nearFade) {
         a *= clamp((float)((dist - 2.0) / 5.0), 0.12F, 1.0F);
      }

      if (!WaypointStore.throughWalls && blocked(mc, w, eye, dist)) {
         a *= 0.3F;
      }

      return a;
   }

   private static boolean blocked(Minecraft mc, Waypoint w, Vec3 eye, double dist) {
      if (dist > 192.0 || mc.level == null || mc.player == null) {
         return false;
      }

      long now = System.currentTimeMillis();
      Long at = OCCLUDED_AT.get(w.id);
      if (at != null && now - at < 200L) {
         return OCCLUDED.getOrDefault(w.id, false);
      }

      Vec3 target = new Vec3(w.cx(), w.y + 1.0, w.cz());
      boolean hit;
      try {
         HitResult r = mc.level.clip(new ClipContext(eye, target, ClipContext.Block.VISUAL, ClipContext.Fluid.NONE, mc.player));
         hit = r.getType() != HitResult.Type.MISS && r.getLocation().distanceToSqr(target) > 2.25;
      } catch (RuntimeException e) {
         hit = false;
      }

      OCCLUDED.put(w.id, hit);
      OCCLUDED_AT.put(w.id, now);
      return hit;
   }

   // ------------------------------------------------------------------ beam

   private static void drawBeam(GuiGraphicsExtractor g, Minecraft mc, Vec3 eye, Entry e, int guiW, int guiH) {
      Waypoint w = e.w;
      double bx = w.cx();
      double bz = w.cz();
      double by = w.y;
      double ty = Math.max(w.y + 96.0, 320.0);
      REL_B.set((float)(bx - eye.x), (float)(by - eye.y), (float)(bz - eye.z)).rotate(INV_ROT);
      REL_T.set((float)(bx - eye.x), (float)(ty - eye.y), (float)(bz - eye.z)).rotate(INV_ROT);
      float near = -0.1F;
      if (REL_B.z >= near && REL_T.z >= near) {
         return;
      }

      double t0 = 0.0;
      double t1 = 1.0;
      if (REL_B.z >= near) {
         t0 = (near - REL_B.z) / (REL_T.z - REL_B.z) + 1.0E-4;
      } else if (REL_T.z >= near) {
         t1 = (near - REL_B.z) / (REL_T.z - REL_B.z) - 1.0E-4;
      }

      Vec3 pb = mc.gameRenderer.projectPointToScreen(new Vec3(bx, by + (ty - by) * t0, bz));
      Vec3 pt = mc.gameRenderer.projectPointToScreen(new Vec3(bx, by + (ty - by) * t1, bz));
      float x0 = (float)((pb.x + 1.0) * 0.5 * guiW);
      float y0 = (float)((1.0 - pb.y) * 0.5 * guiH);
      float x1 = (float)((pt.x + 1.0) * 0.5 * guiW);
      float y1 = (float)((1.0 - pt.y) * 0.5 * guiH);
      if (!Float.isFinite(x0) || !Float.isFinite(y0) || !Float.isFinite(x1) || !Float.isFinite(y1)) {
         return;
      }

      int color = w.argb() & 0xFFFFFF;
      int core = lighten(color, 0.45F);
      int half = Math.max(1, Math.min(3, (int)Math.round(36.0 / Math.max(1.0, e.dist))));
      float a = e.alpha;
      float len = (float)Math.hypot(x1 - x0, y1 - y0);
      if (len < 1.0F) {
         return;
      }

      boolean steep = Math.abs(y1 - y0) >= Math.abs(x1 - x0);
      if (steep) {
         float lo = Math.max(-8.0F, Math.min(y0, y1));
         float hi = Math.min(guiH + 8.0F, Math.max(y0, y1));
         for (float y = lo; y < hi; y += 2.0F) {
            float t = (y - y0) / (y1 - y0);
            float x = x0 + (x1 - x0) * t;
            if (x < -8.0F || x > guiW + 8.0F) {
               continue;
            }

            float fade = beamFade(t0 + (t1 - t0) * clamp(t, 0.0F, 1.0F)) * a;
            int ix = Math.round(x);
            int iy = Math.round(y);
            g.fill(ix - half - 1, iy, ix + half + 1, iy + 2, HudChrome.withAlpha(color, 0.22F * fade));
            g.fill(ix - Math.max(0, half - 1), iy, ix + Math.max(1, half - 1), iy + 2, HudChrome.withAlpha(core, 0.75F * fade));
         }
      } else {
         float lo = Math.max(-8.0F, Math.min(x0, x1));
         float hi = Math.min(guiW + 8.0F, Math.max(x0, x1));
         for (float x = lo; x < hi; x += 2.0F) {
            float t = (x - x0) / (x1 - x0);
            float y = y0 + (y1 - y0) * t;
            if (y < -8.0F || y > guiH + 8.0F) {
               continue;
            }

            float fade = beamFade(t0 + (t1 - t0) * clamp(t, 0.0F, 1.0F)) * a;
            int ix = Math.round(x);
            int iy = Math.round(y);
            g.fill(ix, iy - half - 1, ix + 2, iy + half + 1, HudChrome.withAlpha(color, 0.22F * fade));
            g.fill(ix, iy - Math.max(0, half - 1), ix + 2, iy + Math.max(1, half - 1), HudChrome.withAlpha(core, 0.75F * fade));
         }
      }
   }

   /** Strong at the ground, fading out toward the sky. */
   private static float beamFade(double t) {
      float f = (float)(1.0 - t);
      return clamp(f * f * 1.4F, 0.0F, 1.0F);
   }

   // ---------------------------------------------------------------- marker

   private static void drawMarker(GuiGraphicsExtractor g, Font font, Minecraft mc, Waypoint w, int sx, int sy, double dist, float a, float look) {
      float userScale = WaypointStore.scale / 100.0F;
      float distScale = clamp(1.12F - (float)Math.log10(Math.max(1.0, dist)) * 0.17F, 0.72F, 1.08F);
      float s = userScale * distScale;
      boolean focused = look < 36.0F * s + 10.0F;
      int color = w.argb() & 0xFFFFFF;
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(sx, sy);
      pose.scale(s, s);

      // Badge on the spot itself.
      if (WaypointStore.showIcon) {
         HudChrome.circle(g, -8, -8, 16, HudChrome.withAlpha(color, a));
         HudChrome.circle(g, -7, -7, 14, HudChrome.withAlpha(PLATE_BG, 0.92F * a));
         WaypointIcons.draw(g, w.icon, 0, 0, 1, HudChrome.withAlpha(lighten(color, 0.25F), a));
      } else {
         HudChrome.circle(g, -4, -4, 8, HudChrome.withAlpha(0, 0.6F * a));
         HudChrome.circle(g, -3, -3, 6, HudChrome.withAlpha(color, a));
      }

      boolean details = !WaypointStore.lookDetails || focused;
      String name = WaypointStore.showName && details ? w.name : "";
      String distText = WaypointStore.showDistance ? Waypoint.formatDistance(dist) : "";
      LocalPlayer p = mc.player;
      if (!distText.isEmpty() && details && p != null) {
         int dy = (int)Math.round(w.y - p.getY());
         if (Math.abs(dy) >= 3) {
            distText = distText + (dy > 0 ? " ↑" : " ↓") + Math.abs(dy);
         }
      }

      String coords = WaypointStore.showCoords && details ? w.coordsLabel() : "";
      int nameW = name.isEmpty() ? 0 : font.width(name);
      int distW = distText.isEmpty() ? 0 : font.width(distText);
      int line1W = nameW + distW + (nameW > 0 && distW > 0 ? 6 : 0);
      int line2W = coords.isEmpty() ? 0 : font.width(coords);
      if (line1W > 0 || line2W > 0) {
         int lines = (line1W > 0 ? 1 : 0) + (line2W > 0 ? 1 : 0);
         int boxW = Math.max(line1W, line2W) + 12;
         int boxH = lines * 10 + 5;
         int bx = -boxW / 2;
         int by = -10 - boxH - (WaypointStore.showIcon ? 0 : -4);
         float bgA = WaypointStore.bgOpacity / 100.0F;
         boolean shadow = bgA < 0.35F;
         if (bgA > 0.01F) {
            HudChrome.roundFill(g, bx, by, boxW, boxH, 3, HudChrome.withAlpha(PLATE_BG, bgA * 0.9F * a));
            g.fill(bx + 3, by + boxH - 1, bx + boxW - 3, by + boxH, HudChrome.withAlpha(color, 0.9F * a));
         }

         int ty = by + 3;
         if (line1W > 0) {
            int tx = -line1W / 2;
            if (nameW > 0) {
               HudChrome.hudText(g, font, name, tx, ty, HudChrome.withAlpha(0xFFFFFF, a), shadow);
               tx += nameW + 6;
            }

            if (distW > 0) {
               HudChrome.hudText(g, font, distText, tx, ty, HudChrome.withAlpha(lighten(color, 0.35F), a), shadow);
            }

            ty += 10;
         }

         if (line2W > 0) {
            HudChrome.hudText(g, font, coords, -line2W / 2, ty, HudChrome.withAlpha(0xB4B4C0, a), shadow);
         }
      }

      pose.popMatrix();
   }

   // ------------------------------------------------------------ edge arrow

   private static void drawEdgeArrow(GuiGraphicsExtractor g, Font font, Waypoint w, float dx, float dy, double dist, float a, int guiW, int guiH) {
      float len = (float)Math.hypot(dx, dy);
      if (len < 1.0E-4F) {
         dx = 0.0F;
         dy = 1.0F;
         len = 1.0F;
      }

      dx /= len;
      dy /= len;
      float pad = 20.0F;
      float hw = guiW / 2.0F - pad;
      float hh = guiH / 2.0F - pad;
      float t = Math.min(Math.abs(dx) > 1.0E-4F ? hw / Math.abs(dx) : Float.MAX_VALUE, Math.abs(dy) > 1.0E-4F ? hh / Math.abs(dy) : Float.MAX_VALUE);
      float px = guiW / 2.0F + dx * t;
      float py = guiH / 2.0F + dy * t;
      float s = WaypointStore.scale / 100.0F;
      int color = w.argb() & 0xFFFFFF;
      float aa = a * 0.9F;
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(px, py);
      pose.scale(s, s);
      pose.pushMatrix();
      pose.rotate((float)Math.atan2(dy, dx));
      triangle(g, 7, 6, HudChrome.withAlpha(0, 0.55F * aa));
      triangle(g, 6, 5, HudChrome.withAlpha(color, aa));
      pose.popMatrix();
      // Icon and distance sit just inside the arrow.
      int ix = Math.round(-dx * 16.0F);
      int iy = Math.round(-dy * 16.0F);
      if (WaypointStore.showIcon) {
         HudChrome.circle(g, ix - 6, iy - 6, 12, HudChrome.withAlpha(PLATE_BG, 0.85F * aa));
         WaypointIcons.draw(g, w.icon, ix, iy, 1, HudChrome.withAlpha(lighten(color, 0.25F), aa));
      }

      if (WaypointStore.showDistance) {
         String d = Waypoint.formatDistance(dist);
         int tw = font.width(d);
         int ty = iy + (dy < -0.5F ? 9 : (WaypointStore.showIcon ? 8 : -4));
         if (dy > 0.5F) {
            ty = iy - 17;
         }

         HudChrome.hudText(g, font, d, ix - tw / 2, ty, HudChrome.withAlpha(0xFFFFFF, aa), true);
      }

      pose.popMatrix();
   }

   /** Triangle pointing along +x, centered on the origin. */
   private static void triangle(GuiGraphicsExtractor g, int length, int halfH, int color) {
      int x0 = -length / 2;
      for (int c = 0; c < length; c++) {
         int h = Math.round(halfH * (1.0F - (float)c / length));
         g.fill(x0 + c, -h, x0 + c + 1, h + 1, color);
      }
   }

   // ----------------------------------------------------------------- guide

   /** The waypoint the guide follows: the tracked one, or the closest visible one here. */
   public static Waypoint guideTarget(Minecraft mc, String dim, boolean showRegular, boolean showDeath) {
      Waypoint tracked = WaypointStore.byId(WaypointStore.trackedId);
      if (tracked != null && !tracked.hidden && dim.equals(tracked.dimension) && shows(tracked, showRegular, showDeath)) {
         return tracked;
      }

      LocalPlayer p = mc.player;
      if (p == null) {
         return null;
      }

      Waypoint best = null;
      double bestD = Double.MAX_VALUE;
      for (Waypoint w : WaypointStore.all()) {
         if (!w.hidden && dim.equals(w.dimension) && shows(w, showRegular, showDeath)) {
            double d = w.distanceTo(p.getX(), p.getY(), p.getZ());
            if (d < bestD && (WaypointStore.maxDistance <= 0 || d <= WaypointStore.maxDistance)) {
               bestD = d;
               best = w;
            }
         }
      }

      return best;
   }

   private static void drawGuide(GuiGraphicsExtractor g, Font font, Minecraft mc, String dim, boolean showRegular, boolean showDeath, int guiW, int guiH) {
      LocalPlayer p = mc.player;
      Waypoint w = guideTarget(mc, dim, showRegular, showDeath);
      if (p == null || w == null) {
         return;
      }

      double dx = w.cx() - p.getX();
      double dz = w.cz() - p.getZ();
      int dy = (int)Math.round(w.y - p.getY());
      double dist = w.distanceTo(p.getX(), p.getY(), p.getZ());
      float target = (float)Math.toDegrees(Math.atan2(-dx, dz));
      float delta = wrapDelta(target - p.getYRot());
      boolean here = dist < 3.0;
      String where;
      if (here) {
         where = "You're here";
      } else {
         float ad = Math.abs(delta);
         String side = delta > 0.0F ? "right" : "left";
         if (ad < 15.0F) {
            where = "Straight ahead";
         } else if (ad < 60.0F) {
            where = "Ahead, a bit " + side;
         } else if (ad < 120.0F) {
            where = "To your " + side;
         } else if (ad < 165.0F) {
            where = "Behind you, " + side;
         } else {
            where = "Behind you";
         }

         if (Math.abs(dy) >= 3) {
            where = where + " · " + Math.abs(dy) + (dy > 0 ? " up" : " down");
         }
      }

      String you = "You " + (int)Math.floor(p.getX()) + ", " + (int)Math.floor(p.getY()) + ", " + (int)Math.floor(p.getZ());
      String distText = here ? "" : Waypoint.formatDistance(dist);
      int color = w.argb() & 0xFFFFFF;
      float s = clamp(WaypointStore.scale / 100.0F, 0.75F, 1.3F);
      int textW = Math.max(font.width(w.name) + 8 + font.width(distText), Math.max(font.width(where), font.width(you)));
      int bw = 34 + textW + 10;
      int bh = 38;
      int sw = Math.round(bw * s);
      int sh = Math.round(bh * s);
      int x;
      int y;
      if (WaypointStore.guideBottom) {
         x = (guiW - sw) / 2;
         y = guiH - 62 - sh;
      } else if (ModMenuPrefs.on("compass")) {
         HudBounds box = CompassRenderer.bounds(guiW, guiH);
         if (box.y() < guiH / 3) {
            x = box.x() + box.w() / 2 - sw / 2;
            y = box.y() + box.h() + 4;
         } else {
            x = (guiW - sw) / 2;
            y = 4;
         }
      } else {
         x = (guiW - sw) / 2;
         y = 4;
      }

      x = Math.max(2, Math.min(guiW - sw - 2, x));
      float bgA = Math.max(0.35F, WaypointStore.bgOpacity / 100.0F);
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(x, y);
      pose.scale(s, s);
      HudChrome.roundFill(g, 0, 0, bw, bh, 5, HudChrome.withAlpha(PLATE_BG, bgA * 0.9F));
      g.fill(0, 4, 2, bh - 4, HudChrome.withAlpha(color, 1.0F));
      // Direction dial: arrow turns with you, up means straight ahead.
      int dcx = 18;
      int dcy = bh / 2;
      HudChrome.circle(g, dcx - 12, dcy - 12, 24, HudChrome.withAlpha(color, 0.25F));
      HudChrome.circle(g, dcx - 11, dcy - 11, 22, HudChrome.withAlpha(PLATE_BG, 0.95F));
      if (here) {
         WaypointIcons.draw(g, w.icon, dcx, dcy, 2, HudChrome.withAlpha(lighten(color, 0.25F), 1.0F));
      } else {
         pose.pushMatrix();
         pose.translate(dcx, dcy);
         pose.rotate((float)Math.toRadians(delta - 90.0F));
         triangle(g, 14, 6, HudChrome.withAlpha(lighten(color, 0.3F), 1.0F));
         g.fill(-9, -1, -6, 1, HudChrome.withAlpha(lighten(color, 0.3F), 0.8F));
         pose.popMatrix();
      }

      int tx = 34;
      HudChrome.hudText(g, font, w.name, tx, 4, 0xFFFFFFFF, false);
      if (!distText.isEmpty()) {
         HudChrome.hudText(g, font, distText, tx + font.width(w.name) + 8, 4, HudChrome.withAlpha(lighten(color, 0.35F), 1.0F), false);
      }

      HudChrome.hudText(g, font, where, tx, 15, 0xFFC8C8D2, false);
      HudChrome.hudText(g, font, you, tx, 26, 0xFF8E8E9A, false);
      pose.popMatrix();
   }

   // ----------------------------------------------------------------- toast

   private static void drawToast(GuiGraphicsExtractor g, Font font) {
      String t = WaypointController.activeToast();
      if (!t.isEmpty()) {
         int tw = font.width(t) + 20;
         int x = Math.max(8, (g.guiWidth() - tw) / 2);
         int y = g.guiHeight() - 48;
         HudChrome.panel(g, x, y, tw, 20, -536344562, HudChrome.accentBorder(0.4F));
         g.text(font, t, x + 10, y + 6, -1, false);
      }
   }

   // ---------------------------------------------------------------- shared

   static boolean projectWorldToGui(Minecraft mc, Camera camera, Vec3 eye, double wx, double wy, double wz, int guiW, int guiH, float[] out) {
      REL.set((float)(wx - eye.x), (float)(wy - eye.y), (float)(wz - eye.z));
      INV_ROT.set(camera.rotation()).conjugate();
      REL.rotate(INV_ROT);
      if (REL.z >= -0.05F) {
         return false;
      }

      Vec3 ndc = mc.gameRenderer.projectPointToScreen(new Vec3(wx, wy, wz));
      out[0] = (float)((ndc.x + 1.0) * 0.5 * guiW);
      out[1] = (float)((1.0 - ndc.y) * 0.5 * guiH);
      return true;
   }

   public static void drawCompassHints(GuiGraphicsExtractor g, Font font, Minecraft mc, HudBounds compassBox) {
      boolean showRegular = ModMenuPrefs.on("waypoints");
      boolean showDeath = ModMenuPrefs.on("death_waypoints");
      if (anyShown(showRegular, showDeath) && mc.player != null) {
         String dim = WaypointStore.dimensionId(mc);
         LocalPlayer p = mc.player;
         float heading = wrapDeg(p.getYRot());
         int cx = compassBox.x() + compassBox.w() / 2;
         int cy = compassBox.y() + 3;
         float scale = compassBox.w() / 220.0F;

         for (Waypoint w : WaypointStore.all()) {
            if (!w.hidden && dim.equals(w.dimension) && shows(w, showRegular, showDeath)) {
               double dx = w.cx() - p.getX();
               double dz = w.cz() - p.getZ();
               if (WaypointStore.maxDistance > 0 && Math.hypot(dx, dz) > WaypointStore.maxDistance) {
                  continue;
               }

               float bearing = (float)(Math.toDegrees(Math.atan2(dz, dx)) - 90.0);
               float delta = wrapDelta(bearing - heading);
               if (!(Math.abs(delta) > 55.0F)) {
                  int px = cx + Math.round(delta * 2.4F * scale);
                  if (px >= compassBox.x() + 4 && px <= compassBox.x() + compassBox.w() - 4) {
                     int col = w.argb() | 0xFF000000;
                     g.fill(px - 2, cy - 1, px + 3, cy + 4, 0xA0000000);
                     g.fill(px - 1, cy, px + 2, cy + 3, col);
                  }
               }
            }
         }
      }
   }

   private static int lighten(int rgb, float t) {
      int r = rgb >> 16 & 0xFF;
      int gg = rgb >> 8 & 0xFF;
      int b = rgb & 0xFF;
      r = Math.round(r + (255 - r) * t);
      gg = Math.round(gg + (255 - gg) * t);
      b = Math.round(b + (255 - b) * t);
      return r << 16 | gg << 8 | b;
   }

   private static float clamp(float v, float lo, float hi) {
      return Math.max(lo, Math.min(hi, v));
   }

   private static float wrapDeg(float yaw) {
      float h = yaw % 360.0F;
      if (h < 0.0F) {
         h += 360.0F;
      }

      return h;
   }

   private static float wrapDelta(float d) {
      while (d > 180.0F) {
         d -= 360.0F;
      }

      while (d < -180.0F) {
         d += 360.0F;
      }

      return d;
   }
}
