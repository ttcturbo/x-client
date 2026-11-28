package com.xclienthud.mixin;

import com.xclienthud.PvpOptimizer;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.item.EndCrystalItem;
import net.minecraft.world.item.context.UseOnContext;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Crystal Optimizer: the new crystal's "is the spot free?" check ignores the one you just broke. */
@Mixin(EndCrystalItem.class)
public abstract class PvpEndCrystalItemMixin {
   @Inject(method = "useOn", at = @At("HEAD"))
   private void xclienthud$seePastStart(UseOnContext context, CallbackInfoReturnable<InteractionResult> cir) {
      PvpOptimizer.placementCheck(context.getLevel(), true);
   }

   @Inject(method = "useOn", at = @At("RETURN"))
   private void xclienthud$seePastEnd(UseOnContext context, CallbackInfoReturnable<InteractionResult> cir) {
      PvpOptimizer.placementCheck(context.getLevel(), false);
   }
}
