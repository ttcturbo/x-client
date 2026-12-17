package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Holder;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Replays: your own sounds, block breaking and effects, which the server only sends to everyone else. */
@Mixin(ClientLevel.class)
public abstract class ReplayLevelMixin {
   @Inject(method = "playSeededSound(Lnet/minecraft/world/entity/Entity;DDDLnet/minecraft/core/Holder;Lnet/minecraft/sounds/SoundSource;FFJ)V", at = @At("HEAD"))
   private void xclienthud$sound(Entity source, double x, double y, double z, Holder<SoundEvent> sound, SoundSource category, float volume, float pitch, long seed,
      CallbackInfo ci) {
      Replay.onSound(source, x, y, z, sound, category, volume, pitch, seed);
   }

   @Inject(method = "levelEvent", at = @At("HEAD"))
   private void xclienthud$levelEvent(Entity source, int type, BlockPos pos, int data, CallbackInfo ci) {
      Replay.onLevelEvent(source, type, pos, data);
   }

   @Inject(method = "destroyBlockProgress", at = @At("HEAD"))
   private void xclienthud$breaking(int who, BlockPos pos, int progress, CallbackInfo ci) {
      Replay.onBreaking(who, pos, progress);
   }
}
