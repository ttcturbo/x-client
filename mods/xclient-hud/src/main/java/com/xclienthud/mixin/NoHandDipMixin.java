package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.ItemInHandRenderer;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * No Hand Dip: your hand stays put when you switch items or use them, and the new item shows
 * at once. Vanilla only swaps the shown item once the hand has dipped, so just pinning the
 * height kept showing the old item.
 */
@Mixin(ItemInHandRenderer.class)
public abstract class NoHandDipMixin {
   @Shadow
   @Final
   private Minecraft minecraft;
   @Shadow
   private ItemStack mainHandItem;
   @Shadow
   private ItemStack offHandItem;
   @Shadow
   private float mainHandHeight;
   @Shadow
   private float oMainHandHeight;
   @Shadow
   private float offHandHeight;
   @Shadow
   private float oOffHandHeight;

   @Inject(method = "tick", at = @At("TAIL"))
   private void xclienthud$noDip(CallbackInfo ci) {
      LocalPlayer player = this.minecraft.player;
      if (player != null && ModMenuPrefs.on("no_hand_dip") && !player.isHandsBusy()) {
         this.mainHandItem = player.getMainHandItem();
         this.offHandItem = player.getOffhandItem();
         this.mainHandHeight = 1.0F;
         this.oMainHandHeight = 1.0F;
         this.offHandHeight = 1.0F;
         this.oOffHandHeight = 1.0F;
      }
   }

   /** Using an item (placing, eating, throwing) also dips the hand: skip that too. */
   @Inject(method = "itemUsed", at = @At("HEAD"), cancellable = true)
   private void xclienthud$noUseDip(InteractionHand hand, CallbackInfo ci) {
      if (ModMenuPrefs.on("no_hand_dip")) {
         ci.cancel();
      }
   }
}
