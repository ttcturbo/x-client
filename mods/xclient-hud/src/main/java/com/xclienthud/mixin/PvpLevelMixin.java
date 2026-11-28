package com.xclienthud.mixin;

import com.xclienthud.PvpOptimizer;
import java.util.function.Predicate;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.level.Level;
import net.minecraft.world.phys.AABB;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

/** Crystal Optimizer: a see-past raycast or crystal placement check skips crystals you already broke. */
@Mixin(Level.class)
public abstract class PvpLevelMixin {
   @ModifyVariable(
      method = "getEntities(Lnet/minecraft/world/entity/Entity;Lnet/minecraft/world/phys/AABB;Ljava/util/function/Predicate;)Ljava/util/List;",
      at = @At("HEAD"),
      argsOnly = true
   )
   private Predicate<? super Entity> xclienthud$skipBrokenCrystals(Predicate<? super Entity> predicate) {
      return PvpOptimizer.filter((Level)(Object)this, predicate);
   }
}
