package com.tungsahur;

import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.message.v1.ClientReceiveMessageEvents;
import net.fabricmc.fabric.api.event.player.AttackEntityCallback;
import net.fabricmc.fabric.api.event.player.UseBlockCallback;
import net.minecraft.client.Minecraft;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.level.block.BedBlock;
import net.minecraft.world.level.block.RespawnAnchorBlock;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.phys.Vec3;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

public final class TungSahurClient implements ClientModInitializer {
   public static final Logger LOG = LoggerFactory.getLogger("tungsahur");

   @Override
   public void onInitializeClient() {
      Config.load();
      // Fires on the client when you hit something; the kill effect remembers who (an end crystal: its explosion).
      AttackEntityCallback.EVENT.register((player, level, hand, entity, hit) -> {
         if (level.isClientSide() && player == Minecraft.getInstance().player) {
            KillEffect.onAttack(entity);
         }

         return InteractionResult.PASS;
      });
      // Using a respawn anchor or bed can blow it up: players dying near it right after count as your kills.
      UseBlockCallback.EVENT.register((player, level, hand, hit) -> {
         if (level.isClientSide() && player == Minecraft.getInstance().player) {
            BlockState state = level.getBlockState(hit.getBlockPos());
            if (state.getBlock() instanceof RespawnAnchorBlock || state.getBlock() instanceof BedBlock) {
               KillEffect.onBlast(Vec3.atCenterOf(hit.getBlockPos()));
            }
         }

         return InteractionResult.PASS;
      });
      ClientTickEvents.END_CLIENT_TICK.register(KillEffect::tick);
      // Minigames like Sumo never kill: the server announces the win in chat instead ("you beat them").
      ClientReceiveMessageEvents.GAME.register((message, overlay) -> {
         if (!overlay) {
            KillEffect.onServerMessage(message.getString());
         }
      });
   }
}
