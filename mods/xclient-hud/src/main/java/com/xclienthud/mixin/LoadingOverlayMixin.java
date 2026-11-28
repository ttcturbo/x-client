package com.xclienthud.mixin;

import com.xclienthud.BrandingRenderer;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.LoadingOverlay;
import net.minecraft.server.packs.resources.ReloadInstance;
import net.minecraft.util.Mth;
import net.minecraft.util.Util;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(LoadingOverlay.class)
public abstract class LoadingOverlayMixin {
   @Shadow
   @Final
   private Minecraft minecraft;
   @Shadow
   @Final
   private ReloadInstance reload;
   @Shadow
   @Final
   private boolean fadeIn;
   @Shadow
   private float currentProgress;
   @Shadow
   private long fadeOutStart;
   @Shadow
   private long fadeInStart;

   @Shadow
   abstract void extractProgressBar(GuiGraphicsExtractor var1, int var2, int var3, int var4, int var5, float var6);

   @Inject(method = "extractRenderState", at = @At("HEAD"), cancellable = true)
   private void xclienthud$brandedSplash(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick, CallbackInfo ci) {
      ci.cancel();
      int guiW = graphics.guiWidth();
      int guiH = graphics.guiHeight();
      long now = Util.getMillis();
      if (this.fadeIn && this.fadeInStart == -1L) {
         this.fadeInStart = now;
      }

      float fadeOut = this.fadeOutStart > -1L ? (float)(now - this.fadeOutStart) / 1000.0F : -1.0F;
      float fadeInT = this.fadeInStart > -1L ? (float)(now - this.fadeInStart) / 500.0F : -1.0F;
      float alpha;
      if (fadeOut >= 1.0F) {
         if (this.minecraft.gui.screen() != null) {
            this.minecraft.gui.screen().extractRenderStateWithTooltipAndSubtitles(graphics, 0, 0, partialTick);
         } else {
            this.minecraft.gui.hud.extractDeferredSubtitles();
         }

         int a = Mth.ceil((1.0F - Mth.clamp(fadeOut - 1.0F, 0.0F, 1.0F)) * 255.0F);
         graphics.nextStratum();
         graphics.fill(0, 0, guiW, guiH, a << 24 | 526350);
         alpha = 1.0F - Mth.clamp(fadeOut - 1.0F, 0.0F, 1.0F);
      } else if (this.fadeIn) {
         if (this.minecraft.gui.screen() != null && fadeInT < 1.0F) {
            this.minecraft.gui.screen().extractRenderStateWithTooltipAndSubtitles(graphics, mouseX, mouseY, partialTick);
         } else {
            this.minecraft.gui.hud.extractDeferredSubtitles();
         }

         int a = Mth.ceil(Mth.clamp(fadeInT, 0.0, 1.0) * 255.0);
         graphics.nextStratum();
         graphics.fill(0, 0, guiW, guiH, a << 24 | 526350);
         alpha = Mth.clamp(fadeInT, 0.0F, 1.0F);
      } else {
         alpha = 1.0F;
         graphics.nextStratum();
         graphics.fill(0, 0, guiW, guiH, -16250866);
      }

      float actual = this.reload.getActualProgress();
      this.currentProgress = Mth.clamp(this.currentProgress * 0.95F + actual * 0.050000012F, 0.0F, 1.0F);
      BrandingRenderer.drawLoadingSplash(graphics, this.minecraft.font, guiW, guiH, this.currentProgress, alpha);
      if (fadeOut >= 2.0F) {
         this.minecraft.gui.setOverlay(null);
      }
   }
}
