package com.xclienthud.mixin;

import com.xclienthud.BrandTracker;
import com.xclienthud.XClientBrandPayload;
import net.minecraft.client.multiplayer.ClientCommonPacketListenerImpl;
import net.minecraft.network.protocol.common.ClientboundCustomPayloadPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ClientCommonPacketListenerImpl.class)
public abstract class ClientPayloadListenerMixin {
   @Inject(method = "handleCustomPayload", at = @At("HEAD"))
   private void xclienthud$onBrand(ClientboundCustomPayloadPacket packet, CallbackInfo ci) {
      if (packet.payload() instanceof XClientBrandPayload brand) {
         BrandTracker.onBrandPayload(brand.uuid());
      }
   }
}
