package com.xclienthud;

import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.resource.GraphicsResourceAllocator;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.LevelTargetBundle;
import net.minecraft.client.renderer.PostChain;
import net.minecraft.resources.Identifier;

/** Saturation post effect on the world image (before the HUD), one baked preset per 10% step. */
public final class ColorGrade {
   private static boolean failed;

   private ColorGrade() {
   }

   public static void apply(RenderTarget mainTarget, GraphicsResourceAllocator pool) {
      if (failed || mainTarget == null || pool == null) {
         return;
      }

      Minecraft mc = Minecraft.getInstance();
      if (mc == null || mc.level == null || mc.player == null || !ModMenuPrefs.on("saturation")) {
         return;
      }

      int level = ModMenuPrefs.saturationLevel();
      if (level == 10) {
         return;
      }

      try {
         Identifier id = Identifier.fromNamespaceAndPath("xclienthud", "saturation_" + level);
         PostChain chain = mc.getShaderManager().getPostChain(id, LevelTargetBundle.MAIN_TARGETS);
         if (chain == null) {
            failed = true;
            XClientHudClient.LOGGER.warn("Saturation post chain missing ({})", id);
            return;
         }

         chain.process(mainTarget, pool);
      } catch (Throwable t) {
         failed = true;
         XClientHudClient.LOGGER.warn("Saturation disabled: {}", t.toString());
      }
   }
}
