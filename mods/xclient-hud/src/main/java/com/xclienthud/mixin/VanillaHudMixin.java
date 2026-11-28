package com.xclienthud.mixin;

import com.xclienthud.ArmorRenderer;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.VanillaHud;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Wraps each vanilla HUD draw at its call site (not inside the method), so a piece that a "Hide ..." module
 * cancels still leaves the matrix stack balanced.
 */
@Mixin(Hud.class)
public abstract class VanillaHudMixin {
   @Shadow
   @Final
   private Minecraft minecraft;

   @Shadow
   public abstract boolean isHidden();

   @Shadow
   public abstract Font getFont();

   @Inject(method = "extractRenderState", at = @At("HEAD"))
   private void xclienthud$frame(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.frame(g.guiWidth(), g.guiHeight());
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractEffects"), require = 1)
   private void xclienthud$begin1(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.EFFECTS);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractEffects", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end1(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractBossOverlay"), require = 1)
   private void xclienthud$begin2(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.BOSS_BARS);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractBossOverlay", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end2(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractScoreboardSidebar"), require = 1)
   private void xclienthud$begin3(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.SCOREBOARD);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractScoreboardSidebar", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end3(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractOverlayMessage"), require = 1)
   private void xclienthud$begin4(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.ACTION_BAR);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractOverlayMessage", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end4(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractTitle"), require = 1)
   private void xclienthud$begin5(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.TITLE);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractTitle", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end5(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractChat"), require = 1)
   private void xclienthud$begin6(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.CHAT);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractChat", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end6(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractTabList"), require = 1)
   private void xclienthud$begin7(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.TAB_LIST);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractTabList", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end7(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractItemHotbar"), require = 1)
   private void xclienthud$begin8(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.HOTBAR);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractItemHotbar", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end8(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
      // X Client's armor panel has its own position, so it is drawn outside the moved hotbar.
      ModMenuPrefs.tick();
      if (!this.isHidden() && this.minecraft.player != null) {
         ArmorRenderer.draw(g, this.getFont(), this.minecraft.player);
      }
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/spectator/SpectatorGui;extractHotbar"), require = 1)
   private void xclienthud$begin9(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.HOTBAR);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/spectator/SpectatorGui;extractHotbar", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end9(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractVehicleHealth"), require = 1)
   private void xclienthud$begin10(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.MOUNT);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractVehicleHealth", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end10(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/contextualbar/ContextualBar;extractBackground"), require = 1)
   private void xclienthud$begin11(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.XP);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/contextualbar/ContextualBar;extractBackground", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end11(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/contextualbar/ContextualBar;extractExperienceLevel"), require = 1)
   private void xclienthud$begin12(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.XP);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/contextualbar/ContextualBar;extractExperienceLevel", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end12(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/contextualbar/ContextualBar;extractRenderState"), require = 1)
   private void xclienthud$begin13(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.XP);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/contextualbar/ContextualBar;extractRenderState", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end13(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractSelectedItemName"), require = 1)
   private void xclienthud$begin14(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.ITEM_NAME);
   }

   @Inject(method = "extractHotbarAndDecorations", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractSelectedItemName", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end14(GuiGraphicsExtractor g, DeltaTracker d, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractArmor"), require = 1)
   private void xclienthud$begin15(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.ARMOR);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractArmor", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end15(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractHearts"), require = 1)
   private void xclienthud$begin16(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.HEARTS);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractHearts", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end16(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractFood"), require = 1)
   private void xclienthud$begin17(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.HUNGER);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractFood", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end17(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractAirBubbles"), require = 1)
   private void xclienthud$begin18(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.AIR);
   }

   @Inject(method = "extractPlayerHealth", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/Hud;extractAirBubbles", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end18(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "extractSubtitleOverlay", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/SubtitleOverlay;extractRenderState"), require = 1)
   private void xclienthud$begin19(GuiGraphicsExtractor g, boolean deferred, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.SUBTITLES);
   }

   @Inject(method = "extractSubtitleOverlay", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/SubtitleOverlay;extractRenderState", shift = At.Shift.AFTER), require = 1)
   private void xclienthud$end19(GuiGraphicsExtractor g, boolean deferred, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @Inject(method = "lambda$extractSubtitleOverlay$0", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/SubtitleOverlay;extractRenderState"), require = 0)
   private void xclienthud$begin20(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.SUBTITLES);
   }

   @Inject(method = "lambda$extractSubtitleOverlay$0", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/SubtitleOverlay;extractRenderState", shift = At.Shift.AFTER), require = 0)
   private void xclienthud$end20(GuiGraphicsExtractor g, CallbackInfo ci) {
      VanillaHud.end(g);
   }
}
