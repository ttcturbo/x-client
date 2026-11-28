package com.xclienthud.mixin;

import com.xclienthud.PvpOptimizer;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.BlockPos;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Crystal Optimizer hides broken crystals; Anchor Optimizer keeps a detonated anchor cleared. */
@Mixin(ClientLevel.class)
public abstract class PvpClientLevelMixin {
   @Inject(method = "entitiesForRendering", at = @At("RETURN"), cancellable = true)
   private void xclienthud$hideBrokenCrystals(CallbackInfoReturnable<Iterable<Entity>> cir) {
      Iterable<Entity> all = cir.getReturnValue();
      Iterable<Entity> shown = PvpOptimizer.forRendering(all);
      if (shown != all) {
         cir.setReturnValue(shown);
      }
   }

   @Inject(
      method = "setBlock(Lnet/minecraft/core/BlockPos;Lnet/minecraft/world/level/block/state/BlockState;II)Z",
      at = @At("HEAD"),
      cancellable = true
   )
   private void xclienthud$keepAnchorCleared(BlockPos pos, BlockState state, int flags, int maxUpdateDepth, CallbackInfoReturnable<Boolean> cir) {
      if (PvpOptimizer.blockRestore(pos, state)) {
         cir.setReturnValue(false);
      }
   }
}
