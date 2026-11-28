package com.xclienthud.mixin;

import com.xclienthud.CrystalSounds;
import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Minecraft;
import net.minecraft.client.resources.sounds.EntityBoundSoundInstance;
import net.minecraft.client.resources.sounds.SimpleSoundInstance;
import net.minecraft.client.resources.sounds.SoundInstance;
import net.minecraft.client.sounds.SoundManager;
import net.minecraft.client.sounds.SoundEngine.PlayResult;
import net.minecraft.resources.Identifier;
import net.minecraft.sounds.SoundEvents;
import net.minecraft.sounds.SoundSource;
import net.minecraft.world.entity.Entity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(SoundManager.class)
public abstract class SoundManagerMixin {
   @Unique
   private static SoundInstance xclienthud$lastTotem;

   @Shadow
   public abstract void stop(SoundInstance var1);

   @Shadow
   public abstract void stop(Identifier var1, SoundSource var2);

   @Unique
   private static boolean xclienthud$isTotem(SoundInstance sound) {
      if (sound == null) {
         return false;
      }

      Identifier id = sound.getIdentifier();
      if (id == null) {
         return false;
      }

      String path = id.getPath();
      return "item.totem.use".equals(path) || "xclient/totem_pop".equals(path);
   }

   @Unique
   private static Entity xclienthud$host(SoundInstance sound) {
      Minecraft mc = Minecraft.getInstance();
      if (mc.player == null) {
         return null;
      }

      double dx = sound.getX() - mc.player.getX();
      double dy = sound.getY() - mc.player.getY();
      double dz = sound.getZ() - mc.player.getZ();
      if (dx * dx + dy * dy + dz * dz <= 9.0) {
         return mc.player;
      }

      Entity best = mc.player;
      double bestD = Double.MAX_VALUE;
      if (mc.level != null) {
         for (Entity entity : mc.level.entitiesForRendering()) {
            double dist = entity.distanceToSqr(sound.getX(), sound.getY(), sound.getZ());
            if (dist < bestD) {
               bestD = dist;
               best = entity;
            }
         }
      }

      return best;
   }

   @Inject(method = "play", at = @At("HEAD"), cancellable = true)
   private void xclienthud$followTotem(SoundInstance sound, CallbackInfoReturnable<PlayResult> cir) {
      try {
         Identifier sid = sound != null ? sound.getIdentifier() : null;
         if (sid != null && "block.respawn_anchor.charge".equals(sid.getPath())) {
            String mode = CrystalSounds.mode("anchor");
            if ("mute".equals(mode)) {
               cir.setReturnValue(PlayResult.NOT_STARTED);
               return;
            }
            if ("xclient".equals(mode)) {
               SimpleSoundInstance charge = new SimpleSoundInstance(
                  CrystalSounds.anchorChargeEvent(),
                  sound.getSource(),
                  CrystalSounds.volume(),
                  CrystalSounds.pitch(),
                  SoundInstance.createUnseededRandom(),
                  sound.getX(),
                  sound.getY(),
                  sound.getZ()
               );
               cir.setReturnValue(((SoundManager)(Object)this).play(charge));
               return;
            }
         }

         if (!xclienthud$isTotem(sound)) {
            return;
         }

         if (xclienthud$lastTotem != null && xclienthud$lastTotem != sound) {
            this.stop(xclienthud$lastTotem);
         }

         Identifier id = sound.getIdentifier();
         if (id != null) {
            this.stop(id, SoundSource.PLAYERS);
            this.stop(id, SoundSource.MASTER);
            this.stop(id, SoundSource.AMBIENT);
         }

         if (sound instanceof EntityBoundSoundInstance || sound.isRelative()) {
            xclienthud$lastTotem = sound;
            return;
         }

         Entity host = xclienthud$host(sound);
         if (host == null) {
            xclienthud$lastTotem = sound;
            return;
         }

         EntityBoundSoundInstance follow = new EntityBoundSoundInstance(
            SoundEvents.TOTEM_USE, sound.getSource(), 1.0F, 1.0F, host, SoundInstance.createUnseededRandom().nextLong()
         );
         xclienthud$lastTotem = follow;
         cir.setReturnValue(((SoundManager)(Object)this).play(follow));
      } catch (Throwable var6) {
      }
   }
}
