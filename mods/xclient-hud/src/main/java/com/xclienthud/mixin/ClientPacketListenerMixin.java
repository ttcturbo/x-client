package com.xclienthud.mixin;

import com.xclienthud.CrystalSounds;
import com.xclienthud.CrystalTracker;
import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import net.minecraft.network.protocol.game.ClientboundExplodePacket;
import net.minecraft.network.protocol.ping.ClientboundPongResponsePacket;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ClientPacketListener.class)
public abstract class ClientPacketListenerMixin {
   @Unique
   private ClientboundExplodePacket xclienthud$explode;

   /** Times our ping requests for the Ping HUD (runs before vanilla's own handling). */
   @Inject(method = "handlePongResponse", at = @At("HEAD"))
   private void xclienthud$pong(ClientboundPongResponsePacket packet, CallbackInfo ci) {
      com.xclienthud.PingTracker.onPong(packet.time());
   }

   /** Totem pops and deaths for the Totem Pops HUD (TAIL = on the main thread, after vanilla). */
   @Inject(method = "handleEntityEvent", at = @At("RETURN"))
   private void xclienthud$entityEvent(ClientboundEntityEventPacket packet, CallbackInfo ci) {
      net.minecraft.client.Minecraft mc = net.minecraft.client.Minecraft.getInstance();
      if (mc.level != null) {
         com.xclienthud.ExtraHud.onEntityEvent(packet.getEntity(mc.level), packet.getEventId());
      }
   }

   @Inject(method = "handleExplosion", at = @At("HEAD"))
   private void xclienthud$capture(ClientboundExplodePacket packet, CallbackInfo ci) {
      this.xclienthud$explode = packet;
   }

   @Redirect(
      method = "handleExplosion",
      at = @At(
         value = "INVOKE",
         target = "Lnet/minecraft/client/multiplayer/ClientLevel;playLocalSound(DDDLnet/minecraft/sounds/SoundEvent;Lnet/minecraft/sounds/SoundSource;FFZ)V"
      )
   )
   private void xclienthud$crystalPop(
      ClientLevel level, double x, double y, double z, SoundEvent sound, SoundSource source, float volume, float pitch, boolean distanceDelay
   ) {
      ClientboundExplodePacket packet = this.xclienthud$explode;
      String path = sound != null && sound.location() != null ? sound.location().getPath() : "";
      boolean on = ModMenuPrefs.on("crystal");
      boolean crystalBoom = on && packet != null && packet.radius() >= 5.5F && packet.radius() <= 6.5F && CrystalTracker.wasNear(x, y, z);
      boolean anchorBoom = on && !crystalBoom && "block.respawn_anchor.deplete".equals(path);
      String mode = crystalBoom ? CrystalSounds.mode("crystal") : anchorBoom ? CrystalSounds.mode("anchor") : "vanilla";
      if ("mute".equals(mode)) {
         return;
      }
      if ("xclient".equals(mode) && crystalBoom) {
         CrystalSounds.play(level, x, y, z);
      } else if ("xclient".equals(mode)) {
         CrystalSounds.playAnchor(level, x, y, z);
      } else {
         level.playLocalSound(x, y, z, sound, source, volume, pitch, distanceDelay);
      }
   }
}
