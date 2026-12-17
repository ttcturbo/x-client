package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.network.PacketListener;
import net.minecraft.network.protocol.Packet;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Replays: every packet passes here on the main thread, right before the game handles it. */
@Mixin(targets = "net.minecraft.network.PacketProcessor$ListenerAndPacket")
public abstract class ReplayPacketMixin {
   @Shadow
   @Final
   private PacketListener listener;
   @Shadow
   @Final
   private Packet<?> packet;

   @Inject(method = "handle", at = @At("HEAD"))
   private void xclienthud$before(CallbackInfo ci) {
      Replay.beforePacket(this.listener, this.packet);
   }

   @Inject(method = "handle", at = @At("RETURN"))
   private void xclienthud$after(CallbackInfo ci) {
      Replay.afterPacket(this.listener);
   }
}
