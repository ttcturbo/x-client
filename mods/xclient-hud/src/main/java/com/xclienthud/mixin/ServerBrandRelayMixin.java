package com.xclienthud.mixin;

import com.xclienthud.XClientBrandPayload;
import net.minecraft.network.protocol.common.ClientboundCustomPayloadPacket;
import net.minecraft.network.protocol.common.ServerboundCustomPayloadPacket;
import net.minecraft.server.MinecraftServer;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.server.network.ServerGamePacketListenerImpl;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ServerGamePacketListenerImpl.class)
public abstract class ServerBrandRelayMixin {
   @Shadow
   public ServerPlayer player;

   @Inject(method = "handleCustomPayload", at = @At("HEAD"))
   private void xclienthud$relayBrand(ServerboundCustomPayloadPacket packet, CallbackInfo ci) {
      if (packet.payload() instanceof XClientBrandPayload brand && this.player != null) {
         MinecraftServer server = this.player.level().getServer();
         if (server != null) {
            ClientboundCustomPayloadPacket out = new ClientboundCustomPayloadPacket(new XClientBrandPayload(brand.uuid()));

            for (ServerPlayer target : server.getPlayerList().getPlayers()) {
               if (target.connection != null) {
                  target.connection.send(out);
               }
            }
         }
      }
   }
}
