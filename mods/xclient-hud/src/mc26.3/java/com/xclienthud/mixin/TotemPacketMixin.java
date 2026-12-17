package com.xclienthud.mixin;

import com.xclienthud.TotemPop;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientPacketListener;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.network.protocol.game.ClientboundEntityEventPacket;
import net.minecraft.network.protocol.game.ClientboundLevelParticlesPacket;
import net.minecraft.network.protocol.game.ClientboundSoundEntityPacket;
import net.minecraft.network.protocol.game.ClientboundSoundPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** What the server says about totems (RETURN = on the main thread, after vanilla). */
@Mixin(ClientPacketListener.class)
public abstract class TotemPacketMixin {
   @Inject(method = "handleEntityEvent", at = @At("RETURN"))
   private void xclienthud$totemEvent(ClientboundEntityEventPacket packet, CallbackInfo ci) {
      Minecraft mc = Minecraft.getInstance();
      if (mc.level != null) {
         TotemPop.event(packet.getEntity(mc.level), packet.getEventId());
      }
   }

   @Inject(method = "handleSoundEvent", at = @At("RETURN"))
   private void xclienthud$totemSound(ClientboundSoundPacket packet, CallbackInfo ci) {
      LocalPlayer player = Minecraft.getInstance().player;
      if (player != null) {
         TotemPop.sound(packet.getSound().value().location().getPath(), Math.sqrt(player.distanceToSqr(packet.getX(), packet.getY(), packet.getZ())), false);
      }
   }

   @Inject(method = "handleSoundEntityEvent", at = @At("RETURN"))
   private void xclienthud$totemEntitySound(ClientboundSoundEntityPacket packet, CallbackInfo ci) {
      LocalPlayer player = Minecraft.getInstance().player;
      if (player != null) {
         TotemPop.sound(packet.getSound().value().location().getPath(), 999.0, packet.getId() == player.getId());
      }
   }

   @Inject(method = "handleParticleEvent", at = @At("RETURN"))
   private void xclienthud$totemParticles(ClientboundLevelParticlesPacket packet, CallbackInfo ci) {
      LocalPlayer player = Minecraft.getInstance().player;
      if (player != null) {
         TotemPop.particles(String.valueOf(BuiltInRegistries.PARTICLE_TYPE.getKey(packet.particle().getType())),
            Math.sqrt(player.distanceToSqr(packet.x(), packet.y(), packet.z())));
      }
   }
}
