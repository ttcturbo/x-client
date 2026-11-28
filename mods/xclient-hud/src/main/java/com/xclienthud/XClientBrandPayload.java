package com.xclienthud;

import java.util.UUID;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.codec.StreamCodec;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload;
import net.minecraft.network.protocol.common.custom.CustomPacketPayload.Type;
import net.minecraft.resources.Identifier;

public record XClientBrandPayload(UUID uuid) implements CustomPacketPayload {
   public static final Type<XClientBrandPayload> TYPE = new Type(Identifier.fromNamespaceAndPath("xclient", "brand"));
   public static final StreamCodec<FriendlyByteBuf, XClientBrandPayload> STREAM_CODEC = CustomPacketPayload.codec(
      XClientBrandPayload::write, XClientBrandPayload::new
   );

   private XClientBrandPayload(FriendlyByteBuf buf) {
      this(buf.readUUID());
   }

   private void write(FriendlyByteBuf buf) {
      buf.writeUUID(this.uuid);
   }

   public Type<? extends CustomPacketPayload> type() {
      return TYPE;
   }
}
