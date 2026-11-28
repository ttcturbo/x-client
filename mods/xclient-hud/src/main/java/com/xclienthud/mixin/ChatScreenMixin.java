package com.xclienthud.mixin;

import com.mojang.blaze3d.platform.InputConstants;

import com.xclienthud.ChatKeySounds;
import com.xclienthud.VanillaHud;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.input.KeyEvent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(ChatScreen.class)
public abstract class ChatScreenMixin {
   @Inject(method = "keyPressed", at = @At("HEAD"))
   private void xclienthud$chatBackspace(KeyEvent event, CallbackInfoReturnable<Boolean> cir) {
      int key = event.key();
      if (key == InputConstants.KEY_BACKSPACE || key == InputConstants.KEY_DELETE) {
         ChatKeySounds.tap(true);
      }
   }

   /** A moved chat stays moved while typing, and its links click where they are shown. */
   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/ChatComponent;extractRenderState"))
   private void xclienthud$chatBegin(GuiGraphicsExtractor g, int mouseX, int mouseY, float partial, CallbackInfo ci) {
      VanillaHud.begin(g, VanillaHud.Piece.CHAT);
   }

   @Inject(method = "extractRenderState", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/ChatComponent;extractRenderState", shift = At.Shift.AFTER))
   private void xclienthud$chatEnd(GuiGraphicsExtractor g, int mouseX, int mouseY, float partial, CallbackInfo ci) {
      VanillaHud.end(g);
   }

   @ModifyArg(method = "mouseClicked", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/ActiveTextCollector$ClickableStyleFinder;<init>(Lnet/minecraft/client/gui/Font;II)V"), index = 1, require = 0)
   private int xclienthud$chatMouseX(int x) {
      return VanillaHud.chatMouseX(x);
   }

   @ModifyArg(method = "mouseClicked", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/ActiveTextCollector$ClickableStyleFinder;<init>(Lnet/minecraft/client/gui/Font;II)V"), index = 2, require = 0)
   private int xclienthud$chatMouseY(int y) {
      return VanillaHud.chatMouseY(y);
   }
}
