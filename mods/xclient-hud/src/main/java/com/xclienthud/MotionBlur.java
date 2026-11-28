package com.xclienthud;

import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.resource.GraphicsResourceAllocator;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.renderer.LevelTargetBundle;
import net.minecraft.client.renderer.PostChain;
import net.minecraft.resources.Identifier;

public final class MotionBlur {
   private static int warmFrames;
   private static boolean lastEnabled;
   private static boolean failed;

   private MotionBlur() {
   }

   public static void apply(RenderTarget mainTarget, GraphicsResourceAllocator pool) {
      if (!failed && mainTarget != null && pool != null) {
         Minecraft mc = Minecraft.getInstance();
         if (mc != null && mc.level != null && mc.player != null) {
            ModMenuPrefs.tick();
            boolean enabled = ModMenuPrefs.motionBlur();
            if (!enabled) {
               lastEnabled = false;
               warmFrames = 0;
            } else {
               if (!lastEnabled) {
                  warmFrames = 0;
                  lastEnabled = true;
               }

               Screen screen = mc.gui != null ? mc.gui.screen() : null;
               if (screen == null || !screen.isPauseScreen()) {
                  if (warmFrames < 2) {
                     warmFrames++;
                  } else {
                     try {
                        int strength = ModMenuPrefs.motionBlurStrength();
                        Identifier id = Identifier.fromNamespaceAndPath("xclienthud", "motion_blur_" + strength);
                        PostChain chain = mc.getShaderManager().getPostChain(id, LevelTargetBundle.MAIN_TARGETS);
                        if (chain == null) {
                           failed = true;
                           XClientHudClient.LOGGER.warn("Motion blur post chain missing ({})", id);
                           return;
                        }

                        chain.process(mainTarget, pool);
                     } catch (Throwable t) {
                        failed = true;
                        XClientHudClient.LOGGER.warn("Motion blur disabled: {}", t.toString());
                     }
                  }
               }
            }
         } else {
            warmFrames = 0;
         }
      }
   }
}
