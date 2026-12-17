package com.xclienthud.replay;

import java.util.Set;
import net.minecraft.network.protocol.Packet;
import net.minecraft.network.protocol.common.*;
import net.minecraft.network.protocol.cookie.ClientboundCookieRequestPacket;
import net.minecraft.network.protocol.game.*;
import net.minecraft.network.protocol.ping.ClientboundPongResponsePacket;

/** Which packets a replay needs. */
final class ReplayPackets {
   /** About you or your connection, not the world: your inventory, health, menus, keep-alives... */
   private static final Set<Class<?>> PERSONAL = Set.of(
      ClientboundKeepAlivePacket.class, ClientboundPingPacket.class, ClientboundPongResponsePacket.class, ClientboundCustomPayloadPacket.class,
      ClientboundDisconnectPacket.class, ClientboundTransferPacket.class, ClientboundStoreCookiePacket.class, ClientboundCookieRequestPacket.class,
      ClientboundResourcePackPushPacket.class, ClientboundResourcePackPopPacket.class, ClientboundUpdateTagsPacket.class, ClientboundServerLinksPacket.class,
      ClientboundCustomReportDetailsPacket.class, ClientboundShowDialogPacket.class, ClientboundClearDialogPacket.class, ClientboundCommandsPacket.class,
      ClientboundCommandSuggestionsPacket.class, ClientboundCustomChatCompletionsPacket.class, ClientboundDeleteChatPacket.class,
      ClientboundServerDataPacket.class, ClientboundStartConfigurationPacket.class, ClientboundLoginPacket.class, ClientboundBlockChangedAckPacket.class,
      ClientboundChunkBatchStartPacket.class, ClientboundChunkBatchFinishedPacket.class, ClientboundContainerClosePacket.class,
      ClientboundContainerSetContentPacket.class, ClientboundContainerSetDataPacket.class, ClientboundContainerSetSlotPacket.class,
      ClientboundOpenScreenPacket.class, ClientboundMountScreenOpenPacket.class, ClientboundOpenBookPacket.class, ClientboundOpenSignEditorPacket.class,
      ClientboundMerchantOffersPacket.class, ClientboundPlaceGhostRecipePacket.class, ClientboundRecipeBookAddPacket.class,
      ClientboundRecipeBookRemovePacket.class, ClientboundRecipeBookSettingsPacket.class, ClientboundUpdateRecipesPacket.class,
      ClientboundUpdateAdvancementsPacket.class, ClientboundSelectAdvancementsTabPacket.class, ClientboundAwardStatsPacket.class,
      ClientboundSetHealthPacket.class, ClientboundSetExperiencePacket.class, ClientboundPlayerAbilitiesPacket.class, ClientboundPlayerCombatEndPacket.class,
      ClientboundPlayerCombatEnterPacket.class, ClientboundPlayerCombatKillPacket.class, ClientboundPlayerPositionPacket.class,
      ClientboundPlayerRotationPacket.class, ClientboundPlayerLookAtPacket.class, ClientboundMoveVehiclePacket.class, ClientboundSetCameraPacket.class,
      ClientboundSetCursorItemPacket.class, ClientboundSetHeldSlotPacket.class, ClientboundSetPlayerInventoryPacket.class, ClientboundCooldownPacket.class,
      ClientboundTagQueryPacket.class, ClientboundTickingStatePacket.class, ClientboundTickingStepPacket.class);

   /** Over in a moment, so skipped while jumping through a replay or while the recording is paused. */
   private static final Set<Class<?>> MOMENTARY = Set.of(
      ClientboundSoundPacket.class, ClientboundSoundEntityPacket.class, ClientboundStopSoundPacket.class, ClientboundLevelParticlesPacket.class,
      ClientboundLevelEventPacket.class, ClientboundBlockEventPacket.class, ClientboundExplodePacket.class, ClientboundAnimatePacket.class,
      ClientboundSwingAnimationPacket.class, ClientboundHurtAnimationPacket.class, ClientboundDamageEventPacket.class, ClientboundEntityEventPacket.class,
      ClientboundTakeItemEntityPacket.class, ClientboundSystemChatPacket.class, ClientboundDisguisedChatPacket.class, ClientboundPlayerChatPacket.class,
      ClientboundSetActionBarTextPacket.class, ClientboundSetTitleTextPacket.class, ClientboundSetSubtitleTextPacket.class);

   private ReplayPackets() {
   }

   static boolean personal(Packet<?> p) {
      if (p instanceof ClientboundGameEventPacket e) {
         // Weather and loading belong to the world; game mode, credits, death screen and the rest are about you.
         ClientboundGameEventPacket.Type t = e.getEvent();
         return t != ClientboundGameEventPacket.START_RAINING && t != ClientboundGameEventPacket.STOP_RAINING && t != ClientboundGameEventPacket.RAIN_LEVEL_CHANGE
            && t != ClientboundGameEventPacket.THUNDER_LEVEL_CHANGE && t != ClientboundGameEventPacket.LEVEL_CHUNKS_LOAD_START;
      }
      String name = p.getClass().getSimpleName();
      return PERSONAL.contains(p.getClass()) || name.startsWith("ClientboundDebug") || name.startsWith("ClientboundGameTest") || name.startsWith("ClientboundGameRule")
         || name.startsWith("ClientboundLowDisk") || name.startsWith("ClientboundPostEffect");
   }

   static boolean momentary(Packet<?> p) {
      return MOMENTARY.contains(p.getClass());
   }
}
