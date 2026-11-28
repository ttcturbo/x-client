package com.xclienthud.mixin;

import com.xclienthud.VanillaHud;
import net.minecraft.client.renderer.state.gui.BlitRenderState;
import net.minecraft.client.renderer.state.gui.GuiElementRenderState;
import net.minecraft.client.renderer.state.gui.GuiItemRenderState;
import net.minecraft.client.renderer.state.gui.GuiRenderState;
import net.minecraft.client.renderer.state.gui.GuiTextRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Measures what each vanilla HUD piece draws, for the HUD editor's outlines. */
@Mixin(GuiRenderState.class)
public abstract class VanillaHudMeasureMixin {
   @Inject(method = "addItem", at = @At("HEAD"))
   private void xclienthud$addItem(GuiItemRenderState state, CallbackInfo ci) {
      VanillaHud.measure(state);
   }

   @Inject(method = "addText", at = @At("HEAD"))
   private void xclienthud$addText(GuiTextRenderState state, CallbackInfo ci) {
      VanillaHud.measure(state);
   }

   @Inject(method = "addGuiElement", at = @At("HEAD"))
   private void xclienthud$addGuiElement(GuiElementRenderState state, CallbackInfo ci) {
      VanillaHud.measure(state);
   }

   @Inject(method = "addBlitToCurrentLayer", at = @At("HEAD"))
   private void xclienthud$addBlitToCurrentLayer(BlitRenderState state, CallbackInfo ci) {
      VanillaHud.measure(state);
   }
}
