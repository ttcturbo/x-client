package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(LivingEntity.class)
public abstract class LivingEntityMixin {
   private static boolean attackWasDown;
   private static boolean freshHitArmed;

   @Inject(method = "getCurrentSwingDuration", at = @At("RETURN"), cancellable = true)
   private void xclienthud$slowSwing(CallbackInfoReturnable<Integer> cir) {
      LivingEntity self = (LivingEntity)(Object)this;
      if (isLocalPlayer(self) && ModMenuPrefs.on("slow_swing")) {
         int base = cir.getReturnValueI();
         if (base > 0) {
            int speed = ModMenuPrefs.slowSwingSpeed();
            float t = (20 - speed) / 19.0F;
            float mult = 1.35F + t * 16.65F;
            cir.setReturnValue(Math.max(1, Math.round(base * mult)));
         }
      }
   }

   @Inject(method = "swing(Lnet/minecraft/world/InteractionHand;Z)V", at = @At("HEAD"))
   private void xclienthud$resetHandOnFreshHit(InteractionHand hand, boolean updateSelf, CallbackInfo ci) {
      LivingEntity self = (LivingEntity)(Object)this;
      if (isLocalPlayer(self) && ModMenuPrefs.on("slow_swing")) {
         pollAttackEdge();
         if (freshHitArmed) {
            freshHitArmed = false;
            self.swingTime = -1;
            self.attackAnim = 0.0F;
            self.oAttackAnim = 0.0F;
         } else {
            if (!self.swinging) {
               self.attackAnim = 0.0F;
               self.oAttackAnim = 0.0F;
            }
         }
      }
   }

   @Inject(method = "getAttackAnim", at = @At("RETURN"), cancellable = true)
   private void xclienthud$noReverseSwing(float partialTick, CallbackInfoReturnable<Float> cir) {
      LivingEntity self = (LivingEntity)(Object)this;
      if (isLocalPlayer(self) && ModMenuPrefs.on("slow_swing")) {
         pollAttackEdge();
         float raw = cir.getReturnValueF();
         if (!self.swinging) {
            if (raw > 0.12F) {
               cir.setReturnValue(0.0F);
            }
         } else {
            float t = Math.max(0.0F, Math.min(1.0F, raw));
            float eased = t * t * (3.0F - 2.0F * t);
            cir.setReturnValue(eased);
         }
      }
   }

   private static void pollAttackEdge() {
      Minecraft mc = Minecraft.getInstance();
      if (mc != null && mc.options != null) {
         boolean down = mc.options.keyAttack.isDown();
         if (down && !attackWasDown) {
            freshHitArmed = true;
         }

         attackWasDown = down;
      }
   }

   private static boolean isLocalPlayer(LivingEntity self) {
      Minecraft mc = Minecraft.getInstance();
      return mc != null && mc.player instanceof LocalPlayer && self == mc.player;
   }
}
