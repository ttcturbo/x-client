package com.xclienthud.mixin;

import com.xclienthud.CompassRenderer;
import com.xclienthud.CrosshairRenderer;
import com.xclienthud.FpsRenderer;
import com.xclienthud.KeystrokesRenderer;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.PotionsRenderer;
import com.xclienthud.TipsRenderer;
import com.xclienthud.WaypointRenderer;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Hud.class)
public abstract class HudMixin {
   @Shadow
   @Final
   private Minecraft minecraft;

   @Shadow
   public abstract boolean isHidden();

   @Shadow
   public abstract Font getFont();

   /** No Vignette: drops the dark edges vanilla draws around the screen. */
   @Inject(method = "extractVignette", at = @At("HEAD"), cancellable = true)
   private void xclienthud$noVignette(GuiGraphicsExtractor graphics, net.minecraft.world.entity.Entity entity, CallbackInfo ci) {
      if (ModMenuPrefs.on("no_vignette")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractCrosshair", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideVanillaCrosshair(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, CallbackInfo ci) {
      ModMenuPrefs.tick();
      if (ModMenuPrefs.on("crosshair")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractEffects", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideVanillaEffects(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, CallbackInfo ci) {
      ModMenuPrefs.tick();
      if (ModMenuPrefs.on("potions")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractPlayerHealth", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideHealth(GuiGraphicsExtractor graphics, CallbackInfo ci) {
      ModMenuPrefs.tick();
      if (ModMenuPrefs.on("hide_health")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractVehicleHealth", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideVehicleHealth(GuiGraphicsExtractor graphics, CallbackInfo ci) {
      ModMenuPrefs.tick();
      if (ModMenuPrefs.on("hide_health")) {
         ci.cancel();
      }
   }

   @Inject(method = "extractFood", at = @At("HEAD"), cancellable = true)
   private void xclienthud$hideHunger(GuiGraphicsExtractor graphics, Player player, int x, int y, CallbackInfo ci) {
      ModMenuPrefs.tick();
      if (ModMenuPrefs.on("hide_hunger")) {
         ci.cancel();
      }
   }

   /** Food & Saturation: saturation outlines and held-food preview on the vanilla hunger bar (top, right). */
   @Inject(method = "extractFood", at = @At("TAIL"))
   private void xclienthud$foodOverlay(GuiGraphicsExtractor graphics, Player player, int top, int right, CallbackInfo ci) {
      com.xclienthud.FoodOverlay.draw(graphics, player, top, right);
   }

   @Inject(method = "extractRenderState", at = @At("RETURN"))
   private void xclienthud$overlays(GuiGraphicsExtractor graphics, DeltaTracker deltaTracker, CallbackInfo ci) {
      com.xclienthud.FrameStats.frame();
      ModMenuPrefs.tick();
      if (!this.isHidden() && this.minecraft.player != null && !com.xclienthud.replay.Replay.drawHud(graphics, this.minecraft)) {
         CrosshairRenderer.draw(graphics);
         FpsRenderer.draw(graphics, this.getFont(), this.minecraft);
         KeystrokesRenderer.draw(graphics, this.getFont(), this.minecraft);
         CompassRenderer.draw(graphics, this.getFont(), this.minecraft.player);
         TipsRenderer.draw(graphics, this.getFont(), this.minecraft);
         com.xclienthud.ExtraHud.draw(graphics, this.getFont(), this.minecraft);
         PotionsRenderer.draw(graphics, this.getFont(), this.minecraft);
         WaypointRenderer.draw(graphics, this.getFont(), this.minecraft);
         com.xclienthud.ModuleHud.draw(graphics, this.getFont(), this.minecraft);
         // Media Player HUD: last, on top of the other panels. With a screen open ScreenMixin draws it over the screen.
         if (this.minecraft.gui.screen() == null) {
            com.xclienthud.MediaView.draw(graphics);
         }
      }
   }
}
