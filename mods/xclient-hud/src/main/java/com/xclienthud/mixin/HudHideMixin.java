package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.gui.Hud;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Hide Boss Bars, Hide Scoreboard and Hide Titles. */
@Mixin(Hud.class)
public abstract class HudHideMixin {
   @Inject(method = "extractBossOverlay", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideBossBars(CallbackInfo ci) {
      if (ModMenuPrefs.on("hide_boss_bars")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractScoreboardSidebar", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideScoreboard(CallbackInfo ci) {
      if (ModMenuPrefs.on("hide_scoreboard")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractTitle", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideTitles(CallbackInfo ci) {
      if (ModMenuPrefs.on("hide_titles")) {
         ci.cancel();
      }
   }
}
