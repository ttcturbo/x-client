package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import com.mojang.blaze3d.platform.NativeImage;
import com.xclienthud.mixin.OverlayTextureAccessor;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.CameraType;
import net.minecraft.client.KeyMapping.Category;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;

/**
 * Zoom, Free Look, Toggle Sneak, Hit Color and Block Outline. (Hitboxes, Chunk Borders, Low Fire,
 * Clear Water, No Vignette, No Fog and No Hand Dip are single mixins; Low Health Warning and
 * TNT Countdown draw in ModuleHud.)
 */
public final class ModuleController {
   /** Own section in Controls. */
   public static final Category KEYS = Category.register(net.minecraft.resources.Identifier.fromNamespaceAndPath("xclienthud", "modules"));
   public static final KeyMapping ZOOM_KEY = new KeyMapping("key.xclienthud.zoom", Compat.keyboard(), InputConstants.KEY_C, KEYS);
   public static final KeyMapping FREELOOK_KEY = new KeyMapping("key.xclienthud.freelook", Compat.keyboard(), InputConstants.KEY_LALT, KEYS);
   public static final KeyMapping SNAPLOOK_KEY = new KeyMapping("key.xclienthud.snaplook", Compat.keyboard(), InputConstants.KEY_Y, KEYS);
   /** Vanilla's hurt tint: red at 70% (0xB2FF0000). */
   private static final int VANILLA_HIT = 0xB2FF0000;

   private static boolean sneakToggled;
   private static int hitColorApplied = VANILLA_HIT;

   private static boolean freeLook;
   private static float freeYaw;
   private static float freePitch;
   private static CameraType freeLookPrevious;

   private static CameraType snapPrevious;

   private static float zoomShown = 1.0F;
   private static long zoomNanos;

   private ModuleController() {
   }

   public static KeyMapping[] moduleKeys() {
      return new KeyMapping[]{ZOOM_KEY, FREELOOK_KEY, SNAPLOOK_KEY};
   }

   public static void tick(Minecraft mc) {
      if (mc == null) {
         return;
      }

      AutoReconnect.tick(mc);
      toggleSneak(mc);
      syncHitColor(mc);
      freeLook(mc);
      snapLook(mc);
   }

   /** Snap Look: hold Y to look at yourself from the front; let go to go back. */
   private static void snapLook(Minecraft mc) {
      boolean want = ModMenuPrefs.on("snaplook") && !freeLook && mc.player != null && mc.options != null && mc.gui.screen() == null && SNAPLOOK_KEY.isDown();
      if (want && snapPrevious == null) {
         snapPrevious = mc.options.getCameraType();
         mc.options.setCameraType(CameraType.THIRD_PERSON_FRONT);
      } else if (!want && snapPrevious != null) {
         if (mc.options != null) {
            mc.options.setCameraType(snapPrevious);
         }
         snapPrevious = null;
      }
   }

   /** Free Look: hold Left Alt to look around in third person while you keep walking the same way. */
   private static void freeLook(Minecraft mc) {
      boolean want = ModMenuPrefs.on("freelook") && mc.player != null && mc.options != null && mc.gui.screen() == null && FREELOOK_KEY.isDown();
      if (want && !freeLook) {
         freeLook = true;
         freeYaw = mc.player.getYRot();
         freePitch = mc.player.getXRot();
         freeLookPrevious = mc.options.getCameraType();
         if (freeLookPrevious.isFirstPerson()) {
            mc.options.setCameraType(CameraType.THIRD_PERSON_BACK);
         }
      } else if (!want && freeLook) {
         freeLook = false;
         if (mc.options != null && freeLookPrevious != null) {
            mc.options.setCameraType(freeLookPrevious);
         }
         freeLookPrevious = null;
      }
   }

   public static boolean freeLooking() {
      return freeLook;
   }

   public static float freeLookYaw() {
      return freeYaw;
   }

   public static float freeLookPitch() {
      return freePitch;
   }

   /** Returns true when the mouse movement went to the free-look camera instead of the player. */
   public static boolean freeLookTurn(double yaw, double pitch) {
      if (!freeLook) {
         return false;
      }
      freeYaw += (float)yaw * 0.15F;
      freePitch = Math.max(-90.0F, Math.min(90.0F, freePitch + (float)pitch * 0.15F));
      return true;
   }

   /** Hitboxes: the box (and its passenger / dragon-part boxes) in your color; the red eye line stays. */
   public static int hitboxStroke(int vanilla) {
      if (!ModMenuPrefs.on("hitboxes") || vanilla == 0xFFFF0000) {
         return vanilla;
      }
      return 0xFF000000 | ModMenuPrefs.resolveColor(hitboxColor()) & 0xFFFFFF;
   }

   /** Hitboxes: look-direction arrow color, or fully transparent when the arrow is turned off. */
   public static int hitboxArrow(int vanilla) {
      if (!ModMenuPrefs.on("hitboxes")) {
         return vanilla;
      }
      if (!ModMenuPrefs.opt("hitbox_arrow", true)) {
         return 0;
      }
      return 0xFF000000 | ModMenuPrefs.resolveColor(hitboxArrowColor()) & 0xFFFFFF;
   }

   public static String hitboxColor() {
      return ModMenuPrefs.strPref("hitbox_color", "#ffffff");
   }

   public static void setHitboxColor(String hex) {
      ModMenuPrefs.setStrPref("hitbox_color", hex);
   }

   public static String hitboxArrowColor() {
      return ModMenuPrefs.strPref("hitbox_arrow_color", "#2f6bff");
   }

   public static void setHitboxArrowColor(String hex) {
      ModMenuPrefs.setStrPref("hitbox_arrow_color", hex);
   }

   /** Stretched Resolution: width/height ratio the world is projected with, or 0 when off. */
   public static float stretchRatio() {
      if (!ModMenuPrefs.on("stretched_res")) {
         return 0.0F;
      }
      return stretchValue();
   }

   /** Lowest and highest ratio the slider allows (1.00 is square, 1.77 is about native 16:9). */
   public static final float STRETCH_MIN = 1.0F;
   public static final float STRETCH_MAX = 1.77F;

   /** The chosen ratio, whether saved as a preset ("4:3") or from the slider ("1.42"). */
   public static float stretchValue() {
      String v = ModMenuPrefs.strPref("stretched_res_ratio", "4:3");
      float r;
      try {
         if (v.contains(":")) {
            String[] p = v.split(":");
            r = Float.parseFloat(p[0]) / Float.parseFloat(p[1]);
         } else {
            r = Float.parseFloat(v);
         }
      } catch (RuntimeException e) {
         r = 4.0F / 3.0F;
      }
      if (!Float.isFinite(r)) {
         r = 4.0F / 3.0F;
      }
      return Math.max(STRETCH_MIN, Math.min(STRETCH_MAX, r));
   }

   /** Preset name ("4:3") or the ratio from the slider ("1.42"). */
   public static String stretchName() {
      return ModMenuPrefs.strPref("stretched_res_ratio", "4:3");
   }

   public static void setStretch(String ratio) {
      ModMenuPrefs.setStrPref("stretched_res_ratio", ratio);
   }

   /** Block Outline: your color (vanilla is black at 40%). */
   public static int blockOutlineColor(int vanilla) {
      if (!ModMenuPrefs.on("block_outline")) {
         return vanilla;
      }
      return 0xE6000000 | ModMenuPrefs.resolveColor(blockOutline()) & 0xFFFFFF;
   }

   public static String blockOutline() {
      return ModMenuPrefs.strPref("block_outline_color", "accent");
   }

   public static void setBlockOutline(String hex) {
      ModMenuPrefs.setStrPref("block_outline_color", hex);
   }

   private static void toggleSneak(Minecraft mc) {
      if (mc.options == null) {
         return;
      }
      KeyMapping sneak = mc.options.keyShift;
      if (!ModMenuPrefs.on("toggle_sneak") || mc.player == null) {
         if (sneakToggled) {
            sneakToggled = false;
            sneak.setDown(false);
         }
         return;
      }
      while (sneak.consumeClick()) {
         sneakToggled = !sneakToggled;
      }
      if (sneakToggled && mc.gui.screen() == null) {
         sneak.setDown(true);
      }
   }

   /** Hit Color: repaints the red rows of the entity overlay texture. */
   private static void syncHitColor(Minecraft mc) {
      if (mc.gameRenderer == null) {
         return;
      }
      int want = ModMenuPrefs.on("hit_color") ? 0xB2000000 | ModMenuPrefs.resolveColor(hitColor()) & 0xFFFFFF : VANILLA_HIT;
      if (want == hitColorApplied) {
         return;
      }
      try {
         DynamicTexture tex = ((OverlayTextureAccessor)mc.gameRenderer.overlayTexture()).xclienthud$texture();
         NativeImage img = tex.getPixels();
         if (img == null) {
            return;
         }
         for (int y = 0; y < 8; y++) {
            for (int x = 0; x < 16; x++) {
               img.setPixel(x, y, want);
            }
         }
         tex.upload();
         hitColorApplied = want;
      } catch (Throwable t) {
         XClientHudClient.LOGGER.debug("Hit color: {}", t.toString());
         hitColorApplied = want;
      }
   }

   public static String hitColor() {
      return ModMenuPrefs.strPref("hit_color_value", "#ff2a6d");
   }

   public static void setHitColor(String hex) {
      ModMenuPrefs.setStrPref("hit_color_value", hex);
   }

   /** Zoom: hold the key for a smooth 4x zoom. Called with the camera's FOV every frame. */
   public static float zoomFov(float fov) {
      Minecraft mc = Minecraft.getInstance();
      boolean held = ModMenuPrefs.on("zoom") && mc != null && mc.gui.screen() == null && ZOOM_KEY.isDown();
      float target = held ? 0.25F : 1.0F;
      long now = System.nanoTime();
      float dt = zoomNanos == 0L ? 0.0F : Math.min(0.1F, (now - zoomNanos) / 1.0E9F);
      zoomNanos = now;
      zoomShown += (target - zoomShown) * (1.0F - (float)Math.exp(-16.0F * dt));
      if (Math.abs(target - zoomShown) < 0.002F) {
         zoomShown = target;
      }
      return fov * zoomShown;
   }

   /** Mouse feels the same while zoomed: turn speed scales with the zoom. */
   public static double zoomSensitivity() {
      return zoomShown;
   }
}
