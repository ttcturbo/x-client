package com.xclienthud;

import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.item.PrimedTnt;
import net.minecraft.world.phys.Vec3;
import org.joml.Quaternionf;
import org.joml.Vector3f;

/** Modules that draw on the HUD: Low Health Warning and TNT Countdown. */
public final class ModuleHud {
   private static final Quaternionf INV_ROT = new Quaternionf();
   private static final Vector3f REL = new Vector3f();

   private ModuleHud() {
   }

   public static void draw(GuiGraphicsExtractor g, Font font, Minecraft mc) {
      if (mc.player == null) {
         return;
      }
      if (ModMenuPrefs.on("low_health_warning")) {
         lowHealth(g, mc);
      }
      if (ModMenuPrefs.on("tnt_countdown")) {
         tntCountdown(g, font, mc);
      }
   }

   /** Pulsing red edges at 3 hearts or less, stronger the lower you are. */
   private static void lowHealth(GuiGraphicsExtractor g, Minecraft mc) {
      float hp = mc.player.getHealth();
      if (hp > 6.0F || hp <= 0.0F || mc.player.isCreative() || mc.player.isSpectator()) {
         return;
      }
      float danger = 1.0F - hp / 6.0F * 0.6F;
      float pulse = 0.75F + 0.25F * (float)Math.sin(System.currentTimeMillis() / 160.0);
      int w = g.guiWidth();
      int h = g.guiHeight();
      int depth = Math.max(16, Math.min(w, h) / 6);
      g.nextStratum();
      for (int i = 0; i < depth; i++) {
         float t = 1.0F - i / (float)depth;
         int a = Math.round(150.0F * danger * pulse * t * t);
         if (a <= 0) {
            continue;
         }
         int c = a << 24 | 0xD01020;
         g.fill(i, i, w - i, i + 1, c);
         g.fill(i, h - i - 1, w - i, h - i, c);
         g.fill(i, i + 1, i + 1, h - i - 1, c);
         g.fill(w - i - 1, i + 1, w - i, h - i - 1, c);
      }
   }

   /** Seconds left on every lit TNT you can see, over the block. */
   private static void tntCountdown(GuiGraphicsExtractor g, Font font, Minecraft mc) {
      Camera camera = mc.gameRenderer.mainCamera();
      if (mc.level == null || !camera.isInitialized()) {
         return;
      }
      Vec3 eye = camera.position();
      INV_ROT.set(camera.rotation()).conjugate();
      int guiW = g.guiWidth();
      int guiH = g.guiHeight();
      boolean any = false;
      for (Entity e : mc.level.entitiesForRendering()) {
         if (!(e instanceof PrimedTnt tnt) || e.distanceToSqr(eye) > 64.0 * 64.0) {
            continue;
         }
         double x = e.getX();
         double y = e.getY() + 1.35;
         double z = e.getZ();
         REL.set((float)(x - eye.x), (float)(y - eye.y), (float)(z - eye.z)).rotate(INV_ROT);
         if (REL.z >= -0.1F) {
            continue; // behind the camera
         }
         Vec3 p = mc.gameRenderer.projectPointToScreen(new Vec3(x, y, z));
         int sx = (int)Math.round((p.x + 1.0) * 0.5 * guiW);
         int sy = (int)Math.round((1.0 - p.y) * 0.5 * guiH);
         if (sx < -40 || sx > guiW + 40 || sy < -20 || sy > guiH + 20) {
            continue;
         }
         float secs = Math.max(0, tnt.getFuse()) / 20.0F;
         String text = String.format(java.util.Locale.ROOT, "%.1fs", secs);
         float f = Math.min(1.0F, secs / 4.0F);
         int r = Math.round(255.0F * Math.min(1.0F, 2.0F * (1.0F - f)));
         int gr = Math.round(255.0F * Math.min(1.0F, 2.0F * f));
         int color = 0xFF000000 | r << 16 | gr << 8 | 0x40;
         if (!any) {
            g.nextStratum();
            any = true;
         }
         int tw = font.width(text);
         HudChrome.hudBox(g, sx - tw / 2 - 5, sy - 6, tw + 10, 15, 4.0F, 0xB0101014);
         g.text(font, text, sx - tw / 2, sy - 2, color, true);
      }
   }
}
