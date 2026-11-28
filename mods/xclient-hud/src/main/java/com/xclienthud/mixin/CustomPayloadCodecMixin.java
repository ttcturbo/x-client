package com.xclienthud.mixin;

import com.google.common.collect.Lists;
import com.xclienthud.XClientBrandPayload;
import java.util.ArrayList;
import net.minecraft.network.protocol.common.ClientboundCustomPayloadPacket;
import net.minecraft.network.protocol.common.ServerboundCustomPayloadPacket;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload.TypeAndCodec;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;

@Mixin({ClientboundCustomPayloadPacket.class, ServerboundCustomPayloadPacket.class})
public abstract class CustomPayloadCodecMixin {
   @Redirect(
      method = "<clinit>",
      at = @At(value = "INVOKE", target = "Lcom/google/common/collect/Lists;newArrayList([Ljava/lang/Object;)Ljava/util/ArrayList;", remap = false)
   )
   private static ArrayList<Object> xclienthud$registerBrand(Object[] elements) {
      ArrayList<Object> list = Lists.newArrayList(elements);
      list.add(new TypeAndCodec(XClientBrandPayload.TYPE, XClientBrandPayload.STREAM_CODEC));
      return list;
   }
}
