package com.xclienthud.mixin;

import net.minecraft.world.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** Minecraft 26.3 keeps the arm swing in LivingEntity.SwingState. */
@Mixin(LivingEntity.SwingState.class)
public interface SwingStateAccessor {
   @Accessor("currentSwing")
   void xclienthud$setCurrentSwing(LivingEntity.SwingDescription swing);

   @Accessor("ticks")
   void xclienthud$setTicks(int ticks);

   @Accessor("animation")
   void xclienthud$setAnimation(float animation);

   @Accessor("oldAnimation")
   void xclienthud$setOldAnimation(float animation);
}
